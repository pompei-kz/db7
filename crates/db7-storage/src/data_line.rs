//! Операции с линией данных и её наборами сегментов.
//!
//! Управляет метаданными, монопольным открытием, выделением сегментов и восстановлением списков свободных сегментов.

use db7_err::p;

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
    let Self { struct_type, segment_size_bytes, segment_count_on_file, data_byte_order, segment_header_size_bytes }: Self = self;
    Self { struct_type: struct_type.to_le(),
           segment_size_bytes: segment_size_bytes.to_le(),
           segment_count_on_file: segment_count_on_file.to_le(),
           data_byte_order,
           segment_header_size_bytes: segment_header_size_bytes.to_le() }
  }
}

impl DataLineMeta {
  fn encode(self) -> [u8; META_PREFIX_BYTES] {
    let Self { struct_type, segment_size_bytes, segment_count_on_file, data_byte_order, segment_header_size_bytes }: Self = self;
    bytemuck::cast(DataLineMetaRecord_DATA { struct_type,
                                             segment_size_bytes,
                                             segment_count_on_file,
                                             data_byte_order: data_byte_order as u8,
                                             segment_header_size_bytes }.convert())
  }

  fn decode(bytes: [u8; META_PREFIX_BYTES]) -> io::Result<Self> {
    let record: DataLineMetaRecord_DATA = bytemuck::cast(bytes);
    let record: DataLineMetaRecord_DATA = record.convert();
    Ok(Self { struct_type: record.struct_type,
              segment_size_bytes: record.segment_size_bytes,
              segment_count_on_file: record.segment_count_on_file,
              data_byte_order: ByteOrder::from_code(record.data_byte_order).ok_or_else(|| {
                                                                             db7_err::with_parameter(
          invalid(
            p!(lggjX3VKWq),
            db7_err::ErrorCode::InvalidDataLineByteOrder,
            "invalid data line byte order",
          ),
          db7_err::ErrorParameter::Unsigned { name: "byte_order", value: record.data_byte_order.into() },
        )
                                                                           })?,
              segment_header_size_bytes: record.segment_header_size_bytes })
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
      return Err(db7_err::with_parameters(invalid(p!(PZxGFUKKW7),
                                                  db7_err::ErrorCode::InvalidDataLineMetadata,
                                                  "invalid data line metadata"),
                                          [db7_err::ErrorParameter::Unsigned { name: "struct_type",
                                                                               value: self.struct_type
                                                                                          .into() },
                                           db7_err::ErrorParameter::Unsigned { name: "segment_size", value: size as u64 },
                                           db7_err::ErrorParameter::Unsigned { name: "header_size", value: header as u64 },
                                           db7_err::ErrorParameter::Unsigned { name: "segments_per_file",
                                                                               value: self.segment_count_on_file
                                                                                          .into() }]));
    }
    if size > capacity {
      return Err(db7_err::with_parameters(bad_input(p!(qQYsJxLf1z),
                                                    db7_err::ErrorCode::SegmentExceedsCacheCapacity,
                                                    "segment exceeds cache capacity"),
                                          [db7_err::ErrorParameter::Unsigned { name: "segment_size", value: size as u64 },
                                           db7_err::ErrorParameter::Unsigned { name: "cache_limit", value: capacity as u64 }]));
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
  #[rustfmt::skip]
  pub async fn create(directory: impl AsRef<Path>,
                      id: DataLineId,
                      options: LineOptions,
                      cache: Arc<SegmentCacheMirror>)
                      -> io::Result<Self> {

    let directory: PathBuf = directory.as_ref()
                                      .to_path_buf();
    let meta: DataLineMeta = DataLineMeta { struct_type: L::STRUCT_TYPE,
                                            segment_size_bytes: options.segment_size_bytes,
                                            segment_count_on_file: options.segment_count_on_file,
                                            data_byte_order: ByteOrder::NATIVE,
                                            segment_header_size_bytes: L::SEGMENT_HEADER_SIZE_BYTES };
    meta.validate::<L>(cache.segment_memory_limit_bytes())
        .map_err(|error: io::Error| line_error(error, &directory, id))?;
    let file_system: Arc<dyn FileSystem> = cache.file_system()
                                                .clone();
    let database_root: PathBuf = cache.database_root()
                                      .to_path_buf();
    let (directory, lease): (PathBuf, Box<dyn StorageFile>) =
      db7_fs::complete_io("операция линии данных", async move {
        let directory: PathBuf = file_system.canonicalize_directory(&directory).await
                                            .map_err(|error: io::Error| db7_err::with_path(p!(AZw8lKR8Vo), error, &directory))?;
        let relative_directory: &Path =
          directory.strip_prefix(&database_root)
                   .map_err(|error: std::path::StripPrefixError| {
                     db7_err::with_parameters(db7_err::reclassify(p!(DbG8AT1LGy),
                                                                  db7_err::ErrorCode::DataLineDirectoryMustBeInsideTheDatabaseRoot,
                                                                  io::ErrorKind::InvalidInput,
                                                                  "data line directory must be inside the database root",
                                                                  io::Error::new(io::ErrorKind::InvalidInput, error)),
                                              [db7_err::ErrorParameter::Path { name: "path", value: directory.clone() },
                                               db7_err::ErrorParameter::Path { name: "database_root", value: database_root.clone() }])
                   })?;
        validate_layout::<L>(id)?;
        for &set in L::SEGMENT_SETS {
          if !free_list::file_indices(file_system.as_ref(), &directory, &L::file_prefix(id, set)).await?.is_empty() {
            return Err(db7_err::with_parameters(db7_err::new(p!(fzAFxg6oiV),
                                                             db7_err::ErrorCode::SegmentFilesAlreadyExist,
                                                             io::ErrorKind::AlreadyExists,
                                                             "segment files already exist"),
                                                [db7_err::ErrorParameter::Path { name: "directory", value: directory.clone() },
                                                 db7_err::ErrorParameter::Unsigned { name: "data_line_id",
                                                                                     value: id.get()
                                                                                              .into() },
                                                 db7_err::ErrorParameter::Text { name: "prefix", value: L::file_prefix(id, set) }]));
          }
        }
        let metadata_path: PathBuf = directory.join(format!("{id}.meta"));
        let file: Box<dyn StorageFile> = file_system.open(&metadata_path, FileMode::CreateNew).await
                                                    .map_err(|error: io::Error| db7_err::with_path(p!(pOK8JYgrak), error, &metadata_path))?;
        file.try_lock().await
            .map_err(|error: io::Error| db7_err::with_path(p!(mBQQyymXEu), error, &metadata_path))?;
        file.write_all_at(0, meta.encode().to_vec()).await
            .map_err(|error: io::Error| db7_err::with_path(p!(JjuQ7RFVaT), error, &metadata_path))?;
        for position in 0..L::SEGMENT_SETS.len() {
          write_head_bytes(file.as_ref(), position, None).await.map_err(|error: io::Error| line_error(error, &metadata_path, id))?;
        }
        file.sync_all().await
            .map_err(|error: io::Error| db7_err::with_path(p!(PNmQ5YREoF), error, &metadata_path))?;
        file_system.sync_directory(&directory).await
                   .map_err(|error: io::Error| db7_err::with_path(p!(SU8WuAPlkm), error, &directory))?;
        Ok::<_, io::Error>((relative_directory.to_path_buf(), file))
      }).await?;
    Ok(Self::new(directory, id, meta, lease, cache))
  }

  /// Открывает существующую линию монопольно, проверяет её метаданные и восстанавливает списки свободных сегментов.
  ///
  /// Возвращает ошибку, если каталог находится вне корня БД, линия уже открыта, размер кеша меньше сегмента
  /// или файлы отсутствуют либо повреждены.
  #[rustfmt::skip]
  pub async fn open(directory: impl AsRef<Path>, id: DataLineId, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {

    let directory: PathBuf = directory.as_ref()
                                      .to_path_buf();
    let file_system: Arc<dyn FileSystem> = cache.file_system()
                                                .clone();
    let database_root: PathBuf = cache.database_root()
                                      .to_path_buf();
    let (directory, lease, meta): (PathBuf, Box<dyn StorageFile>, DataLineMeta) =
      db7_fs::complete_io("операция линии данных", async move {
        let directory: PathBuf = file_system.canonicalize_directory(&directory).await
                                            .map_err(|error: io::Error| db7_err::with_path(p!(SB9lsnhVdw), error, &directory))?;
        let relative_directory: &Path =
          directory.strip_prefix(&database_root)
                   .map_err(|error: std::path::StripPrefixError| {
                     db7_err::with_parameters(db7_err::reclassify(p!(WuZiM7lEHs),
                                                                  db7_err::ErrorCode::DataLineDirectoryMustBeInsideTheDatabaseRoot,
                                                                  io::ErrorKind::InvalidInput,
                                                                  "data line directory must be inside the database root",
                                                                  io::Error::new(io::ErrorKind::InvalidInput, error)),
                                              [db7_err::ErrorParameter::Path { name: "path", value: directory.clone() },
                                               db7_err::ErrorParameter::Path { name: "database_root", value: database_root.clone() }])
                   })?;
        validate_layout::<L>(id)?;
        let metadata_path: PathBuf = directory.join(format!("{id}.meta"));
        let file: Box<dyn StorageFile> = file_system.open(&metadata_path, FileMode::ReadWrite).await
                                                    .map_err(|error: io::Error| db7_err::with_path(p!(NWcZk0jjfH), error, &metadata_path))?;
        file.try_lock().await
            .map_err(|error: io::Error| db7_err::with_path(p!(HtknafVVUk), error, &metadata_path))?;
        let expected: u64 = (META_PREFIX_BYTES + HEAD_BYTES * L::SEGMENT_SETS.len()) as u64;
        let actual: u64 = file.size_bytes().await
                              .map_err(|error: io::Error| db7_err::with_path(p!(cpgpQw7cr4), error, &metadata_path))?;
        if actual != expected {
          return Err(db7_err::with_parameters(invalid(p!(g03GQdnZsx),
                                                      db7_err::ErrorCode::InvalidDataLineMetadataLength,
                                                      "invalid data line metadata length"),
                                              [db7_err::ErrorParameter::Path { name: "path",
                                                                               value: directory.join(format!("{id}.meta")) },
                                               db7_err::ErrorParameter::Unsigned { name: "actual_size", value: actual },
                                               db7_err::ErrorParameter::Unsigned { name: "expected_size", value: expected }]));
        }
        let bytes: Vec<u8> = file.read_exact_at(0, vec![0; META_PREFIX_BYTES]).await
            .map_err(|error: io::Error| db7_err::with_path(p!(xsC9AIMiej), error, &metadata_path))?;
        let meta: DataLineMeta = DataLineMeta::decode(bytes.try_into().expect("metadata size")).map_err(|error: io::Error| line_error(error, &metadata_path, id))?;
        Ok::<_, io::Error>((relative_directory.to_path_buf(), file, meta))
      }).await?;
    let metadata_path: PathBuf = cache.database_root()
                                      .join(&directory)
                                      .join(format!("{id}.meta"));
    meta.validate::<L>(cache.segment_memory_limit_bytes())
        .map_err(|error: io::Error| line_error(error, &metadata_path, id))?;
    let mut line: Self = Self::new(directory, id, meta, lease, cache);
    line.recover()
        .await?;
    Ok(line)
  }

  fn new(directory: PathBuf, id: DataLineId, meta: DataLineMeta, lease: Box<dyn StorageFile>, cache: Arc<SegmentCacheMirror>) -> Self {
    let cache_line: u64 = cache.register_line();
    Self { directory,
           id,
           meta,
           sets: vec![SetState::default(); L::SEGMENT_SETS.len()],
           lease: Arc::from(lease),
           disk_gate: Arc::new(Mutex::new(())),
           cache,
           cache_line,
           recovery_needed: false,
           layout: PhantomData }
  }

  /// Возвращает копию общего заголовка метаданных линии.
  pub fn metadata(&self) -> DataLineMeta {
    self.meta
  }

  /// Возвращает путь к файлу описания структуры `<id>.struct`. Метод не проверяет существование файла.
  pub fn structure_path(&self) -> PathBuf {
    self.cache
        .database_root()
        .join(&self.directory)
        .join(format!("{}.struct", self.id))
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
    self.read_segment_slots(set, index, false, read)
        .await
  }

  pub(crate) async fn read_segment_slots<T>(&self,
                                            set: L::SegmentSet,
                                            index: SegmentIndex,
                                            allow_empty: bool,
                                            read: impl FnOnce(Segment<'_>) -> T)
                                            -> io::Result<T> {
    self.ensure_ready()?;
    let position: usize = self.set_position(set)?;
    let pin: Pin = self.pin(position, index)
                       .await?;
    pin.read(|bytes: &[u8]| Segment::decode(bytes, self.header_size(), allow_empty).map(read))
       .await
  }

  /// Заменяет содержимое выделенного сегмента переданными кортежами и помечает его изменённым.
  /// Для принудительной записи на диск вызовите [`Self::flush`].
  ///
  /// Возвращает ошибку, если сегмент свободен, данные не помещаются или хотя бы один кортеж пуст.
  pub async fn write_tuples(&mut self, set: L::SegmentSet, index: SegmentIndex, tuples: &[&[u8]]) -> io::Result<()> {
    self.write_tuple_slots(set, index, tuples, false)
        .await
  }

  pub(crate) async fn write_tuple_slots(&mut self,
                                        set: L::SegmentSet,
                                        index: SegmentIndex,
                                        tuples: &[&[u8]],
                                        allow_empty: bool)
                                        -> io::Result<()> {
    self.recover_if_needed()
        .await?;
    let position: usize = self.set_position(set)?;
    let header_size: usize = self.header_size();
    segment::check_tuples(self.segment_size(), header_size, tuples, allow_empty)?;
    let pin: Pin = self.pin(position, index)
                       .await?;
    pin.read(|bytes: &[u8]| Segment::decode(bytes, header_size, allow_empty).map(|_: Segment<'_>| ()))
       .await?;
    pin.modify(|bytes: &mut [u8]| segment::write_tuples(bytes, header_size, tuples))
       .await;
    Ok(())
  }

  /// Выделяет пустой сегмент в указанном наборе. Сначала переиспользует голову списка свободных
  /// сегментов и только при пустом списке расширяет набор файлов. Возвращает индекс сегмента внутри набора.
  ///
  /// Ошибка может возникнуть при восстановлении, чтении или сохранении метаданных.
  #[rustfmt::skip]
  pub async fn allocate_segment(&mut self, set: L::SegmentSet) -> io::Result<SegmentIndex> {

    self.recover_if_needed()
        .await?;
    let position: usize = self.set_position(set)?;
    let allocated: SegmentHeader_DATA = SegmentHeader_DATA { state: SegmentState::Allocated, tuple_count: 0 };
    if let Some(index) = self.sets[position].head {
      let pin: Pin = self.pin(position, index)
                         .await?;
      let SegmentState::Free { next_free_segment }: SegmentState = self.header(&pin)
                                                                       .await?
                                                                       .state
      else {
        return Err(db7_err::with_parameters(invalid(p!(mojhJpZr8W),
                                                    db7_err::ErrorCode::FreeListPointsToAnAllocatedSegment,
                                                    "free list points to an allocated segment"),
                                            [db7_err::ErrorParameter::Unsigned { name: "data_line_id",
                                                                                 value: self.id
                                                                                            .get()
                                                                                            .into() },
                                             db7_err::ErrorParameter::Unsigned { name: "segment_index", value: index.0 },
                                             db7_err::ErrorParameter::Text { name: "prefix", value: L::file_prefix(self.id, set) }]));
      };
      self.recovery_needed = true;
      self.write_header(pin, allocated)
          .await?;
      self.publish_head(position, next_free_segment)
          .await?;
      self.recovery_needed = false;
      return Ok(index);
    }

    let index: SegmentIndex = SegmentIndex(self.sets[position].count);
    if index.0 == NO_SEGMENT {
      return Err(db7_err::with_parameter(bad_input(p!(aWowrb2xNU), db7_err::ErrorCode::SegmentIndexExhausted, "segment index exhausted"),
                                         db7_err::ErrorParameter::Unsigned { name: "segment_index", value: index.0 }));
    }
    let key: SegmentKey = self.key(position, index);
    let path: PathBuf = self.cache
                            .database_root()
                            .join(&key.path);
    let size: usize = self.segment_size();
    let mut header: Vec<u8> = vec![0; self.header_size()];
    allocated.write(&mut header, index_width(size));
    self.recovery_needed = true;
    let file_system: Arc<dyn FileSystem> = self.cache
                                               .file_system()
                                               .clone();
    self.disk(move |_: Arc<dyn StorageFile>| async move {
          let file: Box<dyn StorageFile> = file_system.open(&path, FileMode::CreateIfMissing).await
                                                      .map_err(|error: io::Error| db7_err::with_path(p!(PhMTUiVmhM), error, &path))?;
          let actual: u64 = file.size_bytes().await
                                .map_err(|error: io::Error| db7_err::with_path(p!(ZTgh5cDXQC), error, &path))?;
          if actual != key.offset {
            return Err(db7_err::with_parameters(invalid(p!(g2BuvcYp7H),
                                                        db7_err::ErrorCode::UnexpectedSegmentFileLengthBeforeExtension,
                                                        "unexpected segment file length before extension"),
                                                [db7_err::ErrorParameter::Path { name: "path", value: path.clone() },
                                                 db7_err::ErrorParameter::Unsigned { name: "actual_size", value: actual },
                                                 db7_err::ErrorParameter::Unsigned { name: "expected_size", value: key.offset }]));
          }
          let end: u64 =
            key.offset
               .checked_add(size as u64)
               .ok_or_else(|| {
                 db7_err::with_parameters(invalid(p!(AAQjfwLhB5), db7_err::ErrorCode::FileLengthOverflow, "file length overflow"),
                                          [db7_err::ErrorParameter::Path { name: "path", value: path.clone() },
                                           db7_err::ErrorParameter::Unsigned { name: "offset", value: key.offset },
                                           db7_err::ErrorParameter::Unsigned { name: "segment_size", value: size as u64 }])
               })?;
          file.write_all_at(key.offset, header.clone()).await
              .map_err(|error: io::Error| {
                db7_err::with_parameters(db7_err::with_path(p!(lCQZc5E2Gg), error, &path),
                                         [db7_err::ErrorParameter::Unsigned { name: "offset", value: key.offset },
                                          db7_err::ErrorParameter::Unsigned { name: "size", value: header.len() as u64 }])
              })?;
          file.set_len(end).await
              .map_err(|error: io::Error| {
                db7_err::with_parameter(db7_err::with_path(p!(Xm066oxg7V), error, &path),
                                        db7_err::ErrorParameter::Unsigned { name: "length", value: end })
              })?;
          file.sync_all().await
              .map_err(|error: io::Error| db7_err::with_path(p!(j0MwEgs6S1), error, &path))?;
          if key.offset == 0 {
            file_system.sync_directory(path.parent()
                                           .expect("segment file parent")).await
                       .map_err(|error: io::Error| {
                         db7_err::with_path(p!(sOqbl7pZm6),
                                            error,
                                            path.parent()
                                                .expect("segment file parent"))
                       })?;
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
    self.recover_if_needed()
        .await?;
    let position: usize = self.set_position(set)?;
    let pin: Pin = self.pin(position, index)
                       .await?;
    let header: SegmentHeader_DATA = self.header(&pin)
                                         .await?;
    if header.state != SegmentState::Allocated || header.tuple_count != 0 {
      return Err(db7_err::with_parameters(bad_input(p!(RUkdSPdB7A),
                                                    db7_err::ErrorCode::OnlyAllocatedEmptySegmentCanBeReleased,
                                                    "only an allocated empty segment can be released"),
                                          [db7_err::ErrorParameter::Unsigned { name: "data_line_id",
                                                                               value: self.id
                                                                                          .get()
                                                                                          .into() },
                                           db7_err::ErrorParameter::Unsigned { name: "segment_index", value: index.0 },
                                           db7_err::ErrorParameter::Unsigned { name: "tuple_count",
                                                                               value: header.tuple_count
                                                                                            .into() },
                                           db7_err::ErrorParameter::Text { name: "segment_state",
                                                                           value: format!("{:?}", header.state) }]));
    }
    let free: SegmentHeader_DATA =
      SegmentHeader_DATA { state: SegmentState::Free { next_free_segment: self.sets[position].head }, tuple_count: 0 };
    self.recovery_needed = true;
    self.write_header(pin, free)
        .await?;
    self.publish_head(position, Some(index))
        .await?;
    self.recovery_needed = false;
    Ok(())
  }

  /// Записывает и синхронизирует с диском изменённые сегменты этой линии.
  /// При необходимости сначала восстанавливает список свободных сегментов. Ошибка записи передаётся вызывающей стороне.
  pub async fn flush(&mut self) -> io::Result<()> {
    self.recover_if_needed()
        .await?;
    self.cache
        .flush_line(self.cache_line)
        .await
  }

  /// Сверяет списки свободных сегментов с дисковыми заголовками и перестраивает неисправные списки.
  /// Возвращает ошибку, если проверку или корректировку метаданных невозможно завершить.
  #[rustfmt::skip]
  pub async fn recover(&mut self) -> io::Result<()> {

    self.recovery_needed = true;
    self.cache
        .flush_line(self.cache_line)
        .await?;
    let directory: PathBuf = self.cache
                                 .database_root()
                                 .join(&self.directory);
    let id: DataLineId = self.id;
    let meta: DataLineMeta = self.meta;
    let file_system: Arc<dyn FileSystem> = self.cache
                                               .file_system()
                                               .clone();
    let sets: Vec<SetState> =
      self.disk(move |file: Arc<dyn StorageFile>| async move {
            let mut sets: Vec<SetState> = Vec::with_capacity(L::SEGMENT_SETS.len());
            for (position, &set) in L::SEGMENT_SETS.iter().enumerate() {
              let bytes: Vec<u8> = file.read_exact_at(head_offset(position), vec![0; HEAD_BYTES]).await
                  .map_err(|error: io::Error| {
                    db7_err::with_parameters(db7_err::with_place(p!(LRES1tDzsN), error),
                                             [db7_err::ErrorParameter::Unsigned { name: "segment_set_index", value: position as u64 },
                                              db7_err::ErrorParameter::Unsigned { name: "offset", value: head_offset(position) }])
                  })?;
              let head: Option<SegmentIndex> = decode_index(u64::from_le(bytemuck::cast::<[u8; HEAD_BYTES], u64>(bytes.try_into().expect("head size"))));
              let state: SetState = free_list::scan(file_system.as_ref(), &directory, &L::file_prefix(id, set), meta, head).await?;
              if state.head != head {
                write_head(file.as_ref(), position, state.head).await?;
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
      return Err(db7_err::with_parameters(db7_err::other(p!(BU0prk1RAz),
                                                         db7_err::ErrorCode::DataLineRequiresRecoveryAfterAnInterruptedUpdate,
                                                         "data line requires recovery after an interrupted update"),
                                          [db7_err::ErrorParameter::Unsigned { name: "data_line_id",
                                                                               value: self.id
                                                                                          .get()
                                                                                          .into() },
                                           db7_err::ErrorParameter::Path { name: "directory",
                                                                           value: self.cache
                                                                                      .database_root()
                                                                                      .join(&self.directory) }]));
    }
    Ok(())
  }

  async fn recover_if_needed(&mut self) -> io::Result<()> {
    if self.recovery_needed {
      self.recover()
          .await?;
    }
    Ok(())
  }

  fn set_position(&self, set: L::SegmentSet) -> io::Result<usize> {
    L::SEGMENT_SETS.iter()
                   .position(|&entry: &L::SegmentSet| entry == set)
                   .ok_or_else(|| {
                     db7_err::with_parameter(bad_input(p!(n9FXeqEmoq), db7_err::ErrorCode::UnknownSegmentSet, "unknown segment set"),
                                             db7_err::ErrorParameter::Unsigned { name: "data_line_id",
                                                                                 value: self.id
                                                                                            .get()
                                                                                            .into() })
                   })
  }

  fn segment_size(&self) -> usize {
    self.meta
        .segment_size_bytes as usize
  }

  fn header_size(&self) -> usize {
    usize::from(self.meta
                    .segment_header_size_bytes)
  }

  fn key(&self, position: usize, index: SegmentIndex) -> SegmentKey {
    let per_file: u64 = u64::from(self.meta
                                      .segment_count_on_file);
    let prefix: String = L::file_prefix(self.id, L::SEGMENT_SETS[position]);
    SegmentKey { line: self.cache_line,
                 path: self.directory
                           .join(format!("{prefix}{}", index.0 / per_file)),
                 offset: (index.0 % per_file)
                         * u64::from(self.meta
                                         .segment_size_bytes) }
  }

  async fn pin(&self, position: usize, index: SegmentIndex) -> io::Result<Pin> {
    if index.0 >= self.sets[position].count {
      return Err(db7_err::with_parameter(db7_err::with_parameter(bad_input(p!(nDO413eUR7),
                                                                           db7_err::ErrorCode::SegmentIndexOutOfRange,
                                                                           "segment index out of range"),
                                                                 db7_err::ErrorParameter::Unsigned { name: "segment_index",
                                                                                                     value: index.0 }),
                                         db7_err::ErrorParameter::Unsigned { name: "segment_count", value: self.sets[position].count }));
    }
    self.cache
        .get(&self.key(position, index), self.segment_size(), &self.lease)
        .await
  }

  async fn header(&self, pin: &Pin) -> io::Result<SegmentHeader_DATA> {
    pin.read(|bytes: &[u8]| SegmentHeader_DATA::decode(&bytes[..self.header_size()], index_width(bytes.len())))
       .await
  }

  async fn write_header(&self, pin: Pin, header: SegmentHeader_DATA) -> io::Result<()> {
    pin.modify(|bytes: &mut [u8]| {
         let width: usize = index_width(bytes.len());
         header.write(&mut bytes[..self.header_size()], width);
       })
       .await;
    pin.flush()
       .await
  }

  #[rustfmt::skip]
  async fn publish_head(&mut self, position: usize, head: Option<SegmentIndex>) -> io::Result<()> {

    self.disk(move |file: Arc<dyn StorageFile>| async move { write_head(file.as_ref(), position, head).await })
        .await?;
    self.sets[position].head = head;
    Ok(())
  }

  #[rustfmt::skip]
  async fn disk<T: Send + 'static, F: std::future::Future<Output = io::Result<T>> + Send + 'static>(&self, operation: impl FnOnce(Arc<dyn StorageFile>) -> F + Send + 'static) -> io::Result<T> {

    let lease: Arc<dyn StorageFile> = Arc::clone(&self.lease);
    let path: PathBuf = self.cache
                            .database_root()
                            .join(&self.directory)
                            .join(format!("{}.meta", self.id));
    let id: DataLineId = self.id;
    let guard: async_lock::MutexGuardArc<()> = self.disk_gate
                                                   .lock_arc()
                                                   .await;
    db7_fs::complete_io("операция линии данных", async move {
      let _guard: async_lock::MutexGuardArc<()> = guard;
      operation(lease).await.map_err(|error: io::Error| line_error(error, &path, id))
    }).await
  }
}

impl<L: DataLineLayout> Drop for DataLine<L> {
  fn drop(&mut self) {
    self.cache
        .discard_line(self.cache_line);
  }
}

fn head_offset(position: usize) -> u64 {
  (META_PREFIX_BYTES + position * HEAD_BYTES) as u64
}

fn line_error(error: io::Error, path: &Path, id: DataLineId) -> io::Error {
  db7_err::with_parameters(error,
                           [db7_err::ErrorParameter::Path { name: "data_line_path", value: path.to_path_buf() },
                            db7_err::ErrorParameter::Unsigned { name: "data_line_id",
                                                                value: id.get()
                                                                         .into() }])
}

#[rustfmt::skip]
async fn write_head(file: &dyn StorageFile, position: usize, head: Option<SegmentIndex>) -> io::Result<()> {

  write_head_bytes(file, position, head).await?;
  file.sync_data().await
      .map_err(|error: io::Error| {
        db7_err::with_parameter(db7_err::with_place(p!(h5rD2Y0P5x), error),
                                db7_err::ErrorParameter::Unsigned { name: "segment_set_index", value: position as u64 })
      })
}

#[rustfmt::skip]
async fn write_head_bytes(file: &dyn StorageFile, position: usize, head: Option<SegmentIndex>) -> io::Result<()> {

  file.write_all_at(head_offset(position), bytemuck::bytes_of(&encode_index(head).to_le()).to_vec()).await
      .map_err(|error: io::Error| {
        db7_err::with_parameters(db7_err::with_place(p!(WGlBiNJFTK), error),
                                 [db7_err::ErrorParameter::Unsigned { name: "segment_set_index", value: position as u64 },
                                  db7_err::ErrorParameter::Unsigned { name: "offset", value: head_offset(position) },
                                  db7_err::ErrorParameter::Unsigned { name: "head", value: encode_index(head) }])
      })
}

fn validate_layout<L: DataLineLayout>(id: DataLineId) -> io::Result<()> {
  let mut prefixes: Vec<String> = Vec::new();
  for &set in L::SEGMENT_SETS {
    let prefix: String = L::file_prefix(id, set);
    if !prefix.starts_with(&format!("{id}."))
       || !prefix.ends_with('.')
       || !prefix.bytes()
                 .all(|byte: u8| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-')
       || prefixes.contains(&prefix)
    {
      return Err(db7_err::with_parameters(bad_input(p!(Wj3EUBQeoU),
                                                    db7_err::ErrorCode::InvalidOrDuplicateSegmentFilePrefix,
                                                    "invalid or duplicate segment file prefix"),
                                          [db7_err::ErrorParameter::Unsigned { name: "data_line_id",
                                                                               value: id.get()
                                                                                        .into() },
                                           db7_err::ErrorParameter::Text { name: "prefix", value: prefix }]));
    }
    prefixes.push(prefix);
  }
  Ok(())
}

#[cfg(test)]
#[path = "data_line_aatst.rs"]
mod tests;
