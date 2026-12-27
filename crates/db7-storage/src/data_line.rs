//! Операции с линией данных и её наборами сегментов.
//!
//! Управляет метаданными, монопольным открытием, выделением сегментов и восстановлением списков свободных сегментов.

use std::{
  io,
  marker::PhantomData,
  path::{Path, PathBuf},
  sync::Arc,
};

use async_lock::Mutex;
use db7_common::ByteOrder;
use db7_fs::{FileMode, FileSystem, StorageFile};
use db7_segment_cache_mirror::{Pin, SegmentCacheMirror, SegmentKey};

use crate::{
  DataLineId, DataLineLayout, DataLineMeta, LineOptions, Segment, SegmentHeader_DATA, SegmentIndex, SegmentState,
  free_list::{self, SetState},
  segment::{self, HEADER_FIELDS, NO_SEGMENT, bad_input, decode_index, encode_index, index_width, invalid},
};

/// Размер общего префикса метаданных линии в байтах.
const META_PREFIX_BYTES: usize = size_of::<DataLineMetaRecord_DATA>();
const _: () = assert!(META_PREFIX_BYTES == 13);
/// Размер одной ссылки на голову списка свободных сегментов в байтах.
const HEAD_BYTES: usize = 8;

/// Монопольно открытая линия данных. Перед освобождением объекта вызовите [`Self::flush`], чтобы записать изменённые сегменты.
#[rustfmt::skip]
pub struct DataLine<L: DataLineLayout> {

  /// Путь к каталогу линии относительно корня БД.
  directory: PathBuf,

  /// Идентификатор линии и префикс имён её файлов.
  id: DataLineId,

  /// Общий заголовок метаданных с параметрами сегментов.
  meta: DataLineMeta,

  /// Головы свободных списков и число сегментов в порядке `L::SEGMENT_SETS`.
  sets: Vec<SetState>,

  /// Открытый файл метаданных, удерживающий монопольную блокировку линии.
  lease: Arc<dyn StorageFile>,

  /// Блокировка, сериализующая дисковые операции линии вне кеша.
  disk_gate: Arc<Mutex<()>>,

  /// Общее зеркало, через которое линия работает с буферами сегментов.
  cache: Arc<SegmentCacheMirror>,

  /// Идентификатор этого открытия линии в зеркале сегментов.
  cache_line: u64,

  /// Признак незавершённого обновления, после которого требуется восстановить состояние линии.
  recovery_needed: bool,

  /// Маркер типа раскладки линии для параметра `L`.
  layout: PhantomData<L>,
}

/// Двоичный префикс метаданных линии с ещё не проверенным кодом порядка.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct DataLineMetaRecord_DATA {

  /// Код типа структуры.
  struct_type: u16,

  /// Размер сегмента.
  segment_size_bytes: u32,

  /// Число сегментов в файле.
  segment_count_on_file: u32,

  /// Код порядка байтов данных.
  data_byte_order: u8,

  /// Размер заголовка сегмента.
  segment_header_size_bytes: u16,
}

impl DataLineMetaRecord_DATA {
  fn convert(self) -> Self {
    let Self {
      struct_type,
      segment_size_bytes,
      segment_count_on_file,
      data_byte_order,
      segment_header_size_bytes,
    }: Self = self;
    Self {
      struct_type: struct_type.to_le(),
      segment_size_bytes: segment_size_bytes.to_le(),
      segment_count_on_file: segment_count_on_file.to_le(),
      data_byte_order,
      segment_header_size_bytes: segment_header_size_bytes.to_le(),
    }
  }
}

impl DataLineMeta {
  fn encode(self) -> [u8; META_PREFIX_BYTES] {
    let Self {
      struct_type,
      segment_size_bytes,
      segment_count_on_file,
      data_byte_order,
      segment_header_size_bytes,
    }: Self = self;
    bytemuck::cast(
      DataLineMetaRecord_DATA {
        struct_type,
        segment_size_bytes,
        segment_count_on_file,
        data_byte_order: data_byte_order as u8,
        segment_header_size_bytes,
      }
      .convert(),
    )
  }

  fn decode(bytes: [u8; META_PREFIX_BYTES]) -> io::Result<Self> {
    let record: DataLineMetaRecord_DATA = bytemuck::cast(bytes);
    let record: DataLineMetaRecord_DATA = record.convert();
    Ok(Self {
      struct_type: record.struct_type,
      segment_size_bytes: record.segment_size_bytes,
      segment_count_on_file: record.segment_count_on_file,
      data_byte_order: ByteOrder::from_code(record.data_byte_order).ok_or_else(|| invalid("invalid data line byte order"))?,
      segment_header_size_bytes: record.segment_header_size_bytes,
    })
  }

  fn validate<L: DataLineLayout>(self, capacity: usize) -> io::Result<()> {
    let size: usize = self.segment_size_bytes as usize;
    let header: usize = usize::from(self.segment_header_size_bytes);
    if self.struct_type != L::STRUCT_TYPE
      || self.segment_header_size_bytes != L::SEGMENT_HEADER_SIZE_BYTES
      || !(1024..=1_048_576).contains(&size)
      || !size.is_power_of_two()
      || self.segment_count_on_file == 0
      || header < HEADER_FIELDS + index_width(size)
      || header >= size
    {
      return Err(invalid("invalid data line metadata"));
    }
    if size > capacity {
      return Err(bad_input("segment exceeds cache capacity"));
    }
    Ok(())
  }
}

impl<L: DataLineLayout> DataLine<L> {
  /// Создаёт метаданные линии с идентификатором `id` в существующем каталоге и открывает линию монопольно.
  /// Каталог линии должен находиться в корне БД или внутри него.
  /// Порядок байтов пользовательских данных берётся из настроек платформы.
  ///
  pub(crate) fn segment_cache(&self) -> &Arc<SegmentCacheMirror> {
    &self.cache
  }

  /// Возвращает ошибку, если параметры или размер кеша недопустимы, файлы линии уже существуют
  /// либо запись не удалась.
  pub async fn create(
    directory: impl AsRef<Path>,
    id: DataLineId,
    options: LineOptions,
    cache: Arc<SegmentCacheMirror>,
  ) -> io::Result<Self> {
    let directory: PathBuf = directory.as_ref().to_path_buf();
    let meta: DataLineMeta = DataLineMeta {
      struct_type: L::STRUCT_TYPE,
      segment_size_bytes: options.segment_size_bytes,
      segment_count_on_file: options.segment_count_on_file,
      data_byte_order: ByteOrder::NATIVE,
      segment_header_size_bytes: L::SEGMENT_HEADER_SIZE_BYTES,
    };
    meta.validate::<L>(cache.segment_memory_limit_bytes())?;
    let file_system: Arc<dyn FileSystem> = cache.file_system().clone();
    let database_root: PathBuf = cache.database_root().to_path_buf();
    let (directory, lease): (PathBuf, Box<dyn StorageFile>) = blocking::unblock(move || {
      let directory: PathBuf = file_system.canonicalize_directory(&directory)?;
      let relative_directory: &Path = directory
        .strip_prefix(&database_root)
        .map_err(|_: std::path::StripPrefixError| bad_input("data line directory must be inside the database root"))?;
      validate_layout::<L>(id)?;
      for &set in L::SEGMENT_SETS {
        if !free_list::file_indices(file_system.as_ref(), &directory, &L::file_prefix(id, set))?.is_empty() {
          return Err(io::Error::new(io::ErrorKind::AlreadyExists, "segment files already exist"));
        }
      }
      let file: Box<dyn StorageFile> = file_system.open(&directory.join(format!("{id}.meta")), FileMode::CreateNew)?;
      file.try_lock()?;
      file.write_all_at(0, &meta.encode())?;
      for position in 0..L::SEGMENT_SETS.len() {
        write_head_bytes(file.as_ref(), position, None)?;
      }
      file.sync_all()?;
      file_system.sync_directory(&directory)?;
      Ok::<_, io::Error>((relative_directory.to_path_buf(), file))
    })
    .await?;
    Ok(Self::new(directory, id, meta, lease, cache))
  }

  /// Открывает существующую линию монопольно, проверяет её метаданные и восстанавливает списки свободных сегментов.
  ///
  /// Возвращает ошибку, если каталог находится вне корня БД, линия уже открыта, размер кеша меньше сегмента
  /// или файлы отсутствуют либо повреждены.
  pub async fn open(directory: impl AsRef<Path>, id: DataLineId, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    let directory: PathBuf = directory.as_ref().to_path_buf();
    let file_system: Arc<dyn FileSystem> = cache.file_system().clone();
    let database_root: PathBuf = cache.database_root().to_path_buf();
    let (directory, lease, meta): (PathBuf, Box<dyn StorageFile>, DataLineMeta) = blocking::unblock(move || {
      let directory: PathBuf = file_system.canonicalize_directory(&directory)?;
      let relative_directory: &Path = directory
        .strip_prefix(&database_root)
        .map_err(|_: std::path::StripPrefixError| bad_input("data line directory must be inside the database root"))?;
      validate_layout::<L>(id)?;
      let file: Box<dyn StorageFile> = file_system.open(&directory.join(format!("{id}.meta")), FileMode::ReadWrite)?;
      file.try_lock()?;
      let expected: u64 = (META_PREFIX_BYTES + HEAD_BYTES * L::SEGMENT_SETS.len()) as u64;
      if file.size_bytes()? != expected {
        return Err(invalid("invalid data line metadata length"));
      }
      let mut bytes: [u8; META_PREFIX_BYTES] = [0; META_PREFIX_BYTES];
      file.read_exact_at(0, &mut bytes)?;
      Ok::<_, io::Error>((relative_directory.to_path_buf(), file, DataLineMeta::decode(bytes)?))
    })
    .await?;
    meta.validate::<L>(cache.segment_memory_limit_bytes())?;
    let mut line: Self = Self::new(directory, id, meta, lease, cache);
    line.recover().await?;
    Ok(line)
  }

  fn new(directory: PathBuf, id: DataLineId, meta: DataLineMeta, lease: Box<dyn StorageFile>, cache: Arc<SegmentCacheMirror>) -> Self {
    let cache_line: u64 = cache.register_line();
    Self {
      directory,
      id,
      meta,
      sets: vec![SetState::default(); L::SEGMENT_SETS.len()],
      lease: Arc::from(lease),
      disk_gate: Arc::new(Mutex::new(())),
      cache,
      cache_line,
      recovery_needed: false,
      layout: PhantomData,
    }
  }

  /// Возвращает копию общего заголовка метаданных линии.
  pub fn metadata(&self) -> DataLineMeta {
    self.meta
  }

  /// Возвращает путь к файлу описания структуры `<id>.struct`. Метод не проверяет существование файла.
  pub fn structure_path(&self) -> PathBuf {
    self.cache.database_root().join(&self.directory).join(format!("{}.struct", self.id))
  }

  /// Возвращает число сегментов в указанном наборе, включая свободные.
  /// Возвращает ошибку для неизвестного набора или линии, которой требуется восстановление.
  pub fn segment_count(&self, set: L::SegmentSet) -> io::Result<u64> {
    self.ensure_ready()?;
    Ok(self.sets[self.set_position(set)?].count)
  }

  /// Возвращает индекс первого свободного сегмента набора. Пустому списку соответствует `None`.
  /// Возвращает ошибку для неизвестного набора или линии, которой требуется восстановление.
  pub fn free_head(&self, set: L::SegmentSet) -> io::Result<Option<SegmentIndex>> {
    self.ensure_ready()?;
    Ok(self.sets[self.set_position(set)?].head)
  }

  /// Получает выделенный сегмент из кеша и передаёт его проверенное представление в `read`.
  /// Сегмент остаётся закреплённым в кеше до завершения вызова.
  ///
  /// Возвращает ошибку для свободного сегмента, неверного адреса, неверного формата или сбоя ввода-вывода.
  pub async fn read_segment<T>(&self, set: L::SegmentSet, index: SegmentIndex, read: impl FnOnce(Segment<'_>) -> T) -> io::Result<T> {
    self.read_segment_slots(set, index, false, read).await
  }

  pub(crate) async fn read_segment_slots<T>(
    &self,
    set: L::SegmentSet,
    index: SegmentIndex,
    allow_empty: bool,
    read: impl FnOnce(Segment<'_>) -> T,
  ) -> io::Result<T> {
    self.ensure_ready()?;
    let position: usize = self.set_position(set)?;
    let pin: Pin = self.pin(position, index).await?;
    pin
      .read(|bytes: &[u8]| Segment::decode(bytes, self.header_size(), allow_empty).map(read))
      .await
  }

  /// Заменяет содержимое выделенного сегмента переданными кортежами и помечает его изменённым.
  /// Для принудительной записи на диск вызовите [`Self::flush`].
  ///
  /// Возвращает ошибку, если сегмент свободен, данные не помещаются или хотя бы один кортеж пуст.
  pub async fn write_tuples(&mut self, set: L::SegmentSet, index: SegmentIndex, tuples: &[&[u8]]) -> io::Result<()> {
    self.write_tuple_slots(set, index, tuples, false).await
  }

  pub(crate) async fn write_tuple_slots(
    &mut self,
    set: L::SegmentSet,
    index: SegmentIndex,
    tuples: &[&[u8]],
    allow_empty: bool,
  ) -> io::Result<()> {
    self.recover_if_needed().await?;
    let position: usize = self.set_position(set)?;
    let header_size: usize = self.header_size();
    segment::check_tuples(self.segment_size(), header_size, tuples, allow_empty)?;
    let pin: Pin = self.pin(position, index).await?;
    pin
      .read(|bytes: &[u8]| Segment::decode(bytes, header_size, allow_empty).map(|_: Segment<'_>| ()))
      .await?;
    pin
      .modify(|bytes: &mut [u8]| segment::write_tuples(bytes, header_size, tuples))
      .await;
    Ok(())
  }

  /// Выделяет пустой сегмент в указанном наборе. Сначала переиспользует голову списка свободных
  /// сегментов и только при пустом списке расширяет набор файлов. Возвращает индекс сегмента внутри набора.
  ///
  /// Ошибка может возникнуть при восстановлении, чтении или сохранении метаданных.
  pub async fn allocate_segment(&mut self, set: L::SegmentSet) -> io::Result<SegmentIndex> {
    self.recover_if_needed().await?;
    let position: usize = self.set_position(set)?;
    let allocated: SegmentHeader_DATA = SegmentHeader_DATA {
      state: SegmentState::Allocated,
      tuple_count: 0,
    };
    if let Some(index) = self.sets[position].head {
      let pin: Pin = self.pin(position, index).await?;
      let SegmentState::Free { next_free_segment }: SegmentState = self.header(&pin).await?.state else {
        return Err(invalid("free list points to an allocated segment"));
      };
      self.recovery_needed = true;
      self.write_header(pin, allocated).await?;
      self.publish_head(position, next_free_segment).await?;
      self.recovery_needed = false;
      return Ok(index);
    }

    let index: SegmentIndex = SegmentIndex(self.sets[position].count);
    if index.0 == NO_SEGMENT {
      return Err(bad_input("segment index exhausted"));
    }
    let key: SegmentKey = self.key(position, index);
    let path: PathBuf = self.cache.database_root().join(&key.path);
    let size: usize = self.segment_size();
    let mut header: Vec<u8> = vec![0; self.header_size()];
    allocated.write(&mut header, index_width(size));
    self.recovery_needed = true;
    let file_system: Arc<dyn FileSystem> = self.cache.file_system().clone();
    self
      .disk(move |_: &dyn StorageFile| {
        let file: Box<dyn StorageFile> = file_system.open(&path, FileMode::CreateIfMissing)?;
        if file.size_bytes()? != key.offset {
          return Err(invalid("unexpected segment file length before extension"));
        }
        let end: u64 = key.offset.checked_add(size as u64).ok_or_else(|| invalid("file length overflow"))?;
        file.write_all_at(key.offset, &header)?;
        file.set_len(end)?;
        file.sync_all()?;
        if key.offset == 0 {
          file_system.sync_directory(path.parent().expect("segment file parent"))?;
        }
        Ok(())
      })
      .await?;
    self.sets[position].count += 1;
    self.recovery_needed = false;
    Ok(index)
  }

  /// Возвращает пустой выделенный сегмент в список свободных сегментов указанного набора.
  /// Вызывающая сторона обязана заранее удалить все действующие ссылки на сегмент.
  ///
  /// Возвращает ошибку при повторном освобождении, наличии кортежей, неверном адресе или сбое записи.
  pub async fn release_segment(&mut self, set: L::SegmentSet, index: SegmentIndex) -> io::Result<()> {
    self.recover_if_needed().await?;
    let position: usize = self.set_position(set)?;
    let pin: Pin = self.pin(position, index).await?;
    let header: SegmentHeader_DATA = self.header(&pin).await?;
    if header.state != SegmentState::Allocated || header.tuple_count != 0 {
      return Err(bad_input("only an allocated empty segment can be released"));
    }
    let free: SegmentHeader_DATA = SegmentHeader_DATA {
      state: SegmentState::Free {
        next_free_segment: self.sets[position].head,
      },
      tuple_count: 0,
    };
    self.recovery_needed = true;
    self.write_header(pin, free).await?;
    self.publish_head(position, Some(index)).await?;
    self.recovery_needed = false;
    Ok(())
  }

  /// Записывает и синхронизирует с диском изменённые сегменты этой линии.
  /// При необходимости сначала восстанавливает список свободных сегментов. Ошибка записи передаётся вызывающей стороне.
  pub async fn flush(&mut self) -> io::Result<()> {
    self.recover_if_needed().await?;
    self.cache.flush_line(self.cache_line).await
  }

  /// Сверяет списки свободных сегментов с дисковыми заголовками и перестраивает неисправные списки.
  /// Возвращает ошибку, если проверку или корректировку метаданных невозможно завершить.
  pub async fn recover(&mut self) -> io::Result<()> {
    self.recovery_needed = true;
    self.cache.flush_line(self.cache_line).await?;
    let directory: PathBuf = self.cache.database_root().join(&self.directory);
    let id: DataLineId = self.id;
    let meta: DataLineMeta = self.meta;
    let file_system: Arc<dyn FileSystem> = self.cache.file_system().clone();
    let sets: Vec<SetState> = self
      .disk(move |file: &dyn StorageFile| {
        let mut sets: Vec<SetState> = Vec::with_capacity(L::SEGMENT_SETS.len());
        for (position, &set) in L::SEGMENT_SETS.iter().enumerate() {
          let mut bytes: [u8; HEAD_BYTES] = [0; HEAD_BYTES];
          file.read_exact_at(head_offset(position), &mut bytes)?;
          let head: Option<SegmentIndex> = decode_index(u64::from_le(bytemuck::cast(bytes)));
          let state: SetState = free_list::scan(file_system.as_ref(), &directory, &L::file_prefix(id, set), meta, head)?;
          if state.head != head {
            write_head(file, position, state.head)?;
          }
          sets.push(state);
        }
        Ok(sets)
      })
      .await?;
    self.sets = sets;
    self.recovery_needed = false;
    Ok(())
  }

  fn ensure_ready(&self) -> io::Result<()> {
    if self.recovery_needed {
      return Err(io::Error::other("data line requires recovery after an interrupted update"));
    }
    Ok(())
  }

  async fn recover_if_needed(&mut self) -> io::Result<()> {
    if self.recovery_needed {
      self.recover().await?;
    }
    Ok(())
  }

  fn set_position(&self, set: L::SegmentSet) -> io::Result<usize> {
    L::SEGMENT_SETS
      .iter()
      .position(|&entry: &L::SegmentSet| entry == set)
      .ok_or_else(|| bad_input("unknown segment set"))
  }

  fn segment_size(&self) -> usize {
    self.meta.segment_size_bytes as usize
  }

  fn header_size(&self) -> usize {
    usize::from(self.meta.segment_header_size_bytes)
  }

  fn key(&self, position: usize, index: SegmentIndex) -> SegmentKey {
    let per_file: u64 = u64::from(self.meta.segment_count_on_file);
    let prefix: String = L::file_prefix(self.id, L::SEGMENT_SETS[position]);
    SegmentKey {
      line: self.cache_line,
      path: self.directory.join(format!("{prefix}{}", index.0 / per_file)),
      offset: (index.0 % per_file) * u64::from(self.meta.segment_size_bytes),
    }
  }

  async fn pin(&self, position: usize, index: SegmentIndex) -> io::Result<Pin> {
    if index.0 >= self.sets[position].count {
      return Err(bad_input("segment index out of range"));
    }
    self.cache.get(&self.key(position, index), self.segment_size(), &self.lease).await
  }

  async fn header(&self, pin: &Pin) -> io::Result<SegmentHeader_DATA> {
    pin
      .read(|bytes: &[u8]| SegmentHeader_DATA::decode(&bytes[..self.header_size()], index_width(bytes.len())))
      .await
  }

  async fn write_header(&self, pin: Pin, header: SegmentHeader_DATA) -> io::Result<()> {
    pin
      .modify(|bytes: &mut [u8]| {
        let width: usize = index_width(bytes.len());
        header.write(&mut bytes[..self.header_size()], width);
      })
      .await;
    pin.flush().await
  }

  async fn publish_head(&mut self, position: usize, head: Option<SegmentIndex>) -> io::Result<()> {
    self.disk(move |file: &dyn StorageFile| write_head(file, position, head)).await?;
    self.sets[position].head = head;
    Ok(())
  }

  async fn disk<T: Send + 'static>(&self, operation: impl FnOnce(&dyn StorageFile) -> io::Result<T> + Send + 'static) -> io::Result<T> {
    let lease: Arc<dyn StorageFile> = Arc::clone(&self.lease);
    let guard: async_lock::MutexGuardArc<()> = self.disk_gate.lock_arc().await;
    blocking::unblock(move || {
      let _guard: async_lock::MutexGuardArc<()> = guard;
      operation(lease.as_ref())
    })
    .await
  }
}

impl<L: DataLineLayout> Drop for DataLine<L> {
  fn drop(&mut self) {
    self.cache.discard_line(self.cache_line);
  }
}

fn head_offset(position: usize) -> u64 {
  (META_PREFIX_BYTES + position * HEAD_BYTES) as u64
}

fn write_head(file: &dyn StorageFile, position: usize, head: Option<SegmentIndex>) -> io::Result<()> {
  write_head_bytes(file, position, head)?;
  file.sync_data()
}

fn write_head_bytes(file: &dyn StorageFile, position: usize, head: Option<SegmentIndex>) -> io::Result<()> {
  file.write_all_at(head_offset(position), bytemuck::bytes_of(&encode_index(head).to_le()))
}

fn validate_layout<L: DataLineLayout>(id: DataLineId) -> io::Result<()> {
  let mut prefixes: Vec<String> = Vec::new();
  for &set in L::SEGMENT_SETS {
    let prefix: String = L::file_prefix(id, set);
    if !prefix.starts_with(&format!("{id}."))
      || !prefix.ends_with('.')
      || !prefix
        .bytes()
        .all(|byte: u8| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-')
      || prefixes.contains(&prefix)
    {
      return Err(bad_input("invalid or duplicate segment file prefix"));
    }
    prefixes.push(prefix);
  }
  Ok(())
}

#[cfg(test)]
#[path = "data_line_aatst.rs"]
mod tests;
