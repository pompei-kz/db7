//! Раскладка линии данных физической таблицы.
//!
//! Задаёт отдельные наборы сегментных файлов для основных данных и аппендикса и предоставляет операции с ними.

use std::{
  io,
  path::{Path, PathBuf},
  sync::Arc,
};

use db7_fs::{FileMode, FileSystem, StorageFile};
use db7_tr::TransactionShortId;

use crate::{
  DataLine, DataLineLayout, LineOptions, PhysicalTableSegmentSet::Data, RowVersionHeader, RowVersionRef, Segment, SegmentCacheMirror,
  SegmentIndex, aa_row_version::HEADER_BYTES,
};

const VERSION_MARKER: &[u8] = b"DB7V\x01";

/// Набор сегментных файлов физической таблицы. Каждый набор имеет собственную нумерацию сегментов.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub enum PhysicalTableSegmentSet {

  /// Основные сегменты таблицы в файлах `<id>.N`.
  Data,

  /// Сегменты с вынесенными значениями в файлах `<id>.appendix.N`.
  Appendix,
}

/// Раскладка линии физической таблицы. Задаёт код типа, заголовок сегмента и имена файлов обоих наборов.
#[derive(Clone, Copy, Debug)]
pub struct PhysicalTableLayout;

impl DataLineLayout for PhysicalTableLayout {
  type SegmentSet = PhysicalTableSegmentSet;

  const STRUCT_TYPE: u16 = 1;
  const SEGMENT_HEADER_SIZE_BYTES: u16 = 12;
  const SEGMENT_SETS: &'static [PhysicalTableSegmentSet] = &[PhysicalTableSegmentSet::Data, PhysicalTableSegmentSet::Appendix];

  fn file_prefix(id: u32, set: Self::SegmentSet) -> String {
    match set {
      PhysicalTableSegmentSet::Data => format!("{id}."),
      PhysicalTableSegmentSet::Appendix => format!("{id}.appendix."),
    }
  }
}

/// Хранилище сегментов данных и аппендикса физической таблицы.
pub struct PhysicalTable {
  /// Идентификатор физической линии и таблицы.
  id: u32,

  /// Кортежи набора DATA содержат транзакционные заголовки.
  versioned: bool,

  /// Открытая линия физической таблицы с наборами сегментов данных и аппендикса.
  line: DataLine<PhysicalTableLayout>,
}

impl PhysicalTable {
  /// Создаёт линию физической таблицы с наборами `DATA` и `APPENDIX` в существующем каталоге.
  /// Параметры и возможные ошибки описаны в [`DataLine::create`].
  pub async fn create(directory: impl AsRef<Path>, id: u32, options: LineOptions, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    Ok(Self {
      id,
      versioned: false,
      line: DataLine::create(directory, id, options, cache).await?,
    })
  }

  /// Открывает существующую физическую таблицу монопольно, проверяет её тип и списки свободных сегментов.
  /// Определяет наличие заголовков версий по маркеру формата.
  /// Условия и ошибки описаны в [`DataLine::open`].
  pub async fn open(directory: impl AsRef<Path>, id: u32, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    let line: DataLine<PhysicalTableLayout> = DataLine::open(directory, id, cache.clone()).await?;
    let path: PathBuf = line.structure_path().with_extension("versions");
    let fs: Arc<dyn FileSystem> = cache.file_system().clone();
    let versioned: bool = blocking::unblock(move || {
      let file: Box<dyn StorageFile> = match fs.open(&path, FileMode::Read) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
      };
      let mut bytes: [u8; 5] = [0; 5];
      file.read_exact_at(0, &mut bytes)?;
      if bytes != VERSION_MARKER || file.size_bytes()? != bytes.len() as u64 {
        return Err(invalid("invalid row version format marker"));
      }
      Ok(true)
    })
    .await?;
    Ok(Self { id, versioned, line })
  }

  /// Создаёт физическую таблицу с заголовками версий кортежей.
  pub async fn create_versioned(
    directory: impl AsRef<Path>,
    id: u32,
    options: LineOptions,
    cache: Arc<SegmentCacheMirror>,
  ) -> io::Result<Self> {
    let mut table: Self = Self::create(directory, id, options, cache.clone()).await?;
    let path: PathBuf = table.structure_path().with_extension("versions");
    let fs: Arc<dyn FileSystem> = cache.file_system().clone();
    blocking::unblock(move || {
      let file: Box<dyn StorageFile> = fs.open(&path, FileMode::CreateNew)?;
      file.write_all_at(0, VERSION_MARKER)?;
      file.sync_all()?;
      fs.sync_directory(path.parent().expect("table directory"))
    })
    .await?;
    table.versioned = true;
    Ok(table)
  }

  /// Возвращает идентификатор таблицы, равный идентификатору физической линии.
  pub fn id(&self) -> u32 {
    self.id
  }

  /// Указывает, содержат ли кортежи таблицы заголовки версий.
  pub fn has_row_versions(&self) -> bool {
    self.versioned
  }

  /// Возвращает зеркало, обслуживающее сегменты таблицы.
  pub fn segment_cache(&self) -> &Arc<SegmentCacheMirror> {
    self.line.segment_cache()
  }

  /// Возвращает ссылку на открытую линию таблицы.
  pub fn line(&self) -> &DataLine<PhysicalTableLayout> {
    &self.line
  }

  /// Возвращает путь к файлу описания колонок `<id>.struct` этой таблицы.
  pub fn structure_path(&self) -> PathBuf {
    self.line.structure_path()
  }

  /// Выделяет пустой сегмент в выбранном наборе таблицы и возвращает его индекс.
  /// Сначала используются свободные сегменты этого набора. См. [`DataLine::allocate_segment`].
  pub async fn allocate_segment(&mut self, set: PhysicalTableSegmentSet) -> io::Result<SegmentIndex> {
    self.line.allocate_segment(set).await
  }

  /// Читает выделенный сегмент выбранного набора через кеш и вызывает `read` с представлением сегмента.
  /// Ошибки описаны в [`DataLine::read_segment`].
  pub async fn read_segment<T>(
    &self,
    set: PhysicalTableSegmentSet,
    index: SegmentIndex,
    read: impl FnOnce(Segment<'_>) -> T,
  ) -> io::Result<T> {
    self.line.read_segment(set, index, read).await
  }

  /// Заменяет содержимое выделенного сегмента готовыми байтами кортежей.
  /// Ограничения и ошибки описаны в [`DataLine::write_tuples`].
  pub async fn write_tuples(&mut self, set: PhysicalTableSegmentSet, index: SegmentIndex, tuples: &[&[u8]]) -> io::Result<()> {
    self.line.write_tuples(set, index, tuples).await
  }

  /// Возвращает пустой сегмент в список свободных сегментов выбранного набора.
  /// Перед вызовом нужно удалить все действующие ссылки на сегмент. См. [`DataLine::release_segment`].
  pub async fn release_segment(&mut self, set: PhysicalTableSegmentSet, index: SegmentIndex) -> io::Result<()> {
    self.line.release_segment(set, index).await
  }

  /// Сохраняет изменённые сегменты обоих наборов таблицы.
  /// Если запись завершилась ошибкой, возвращает её вызывающей стороне.
  pub async fn flush(&mut self) -> io::Result<()> {
    self.line.flush().await
  }

  /// Читает заголовок и тело версии по её адресу.
  pub async fn read(&self, address: RowVersionRef) -> io::Result<(RowVersionHeader, Vec<u8>)> {
    self.check_address(address)?;
    self
      .read_segment(Data, address.segment, |segment: Segment<'_>| {
        let bytes: &[u8] = segment.tuple(address.tuple).ok_or_else(|| invalid("unknown row version"))?;
        Ok((RowVersionHeader::decode(bytes)?, bytes[HEADER_BYTES..].to_vec()))
      })
      .await?
  }

  /// Добавляет версию и возвращает её постоянный адрес.
  pub async fn append(&mut self, creator: TransactionShortId, body: &[u8]) -> io::Result<RowVersionRef> {
    self.check_row_versions()?;
    let meta: crate::DataLineMeta = self.line.metadata();
    let mut bytes: Vec<u8> = vec![0; HEADER_BYTES];
    RowVersionHeader::new(creator).write(&mut bytes);
    bytes.extend_from_slice(body);
    let size: usize = meta.segment_size_bytes as usize;
    let header: usize = meta.segment_header_size_bytes as usize;
    crate::segment::check_tuples(size, header, &[&bytes])?;

    let count: u64 = self.line.segment_count(Data)?;
    let mut segment: SegmentIndex = SegmentIndex(count.saturating_sub(1));
    let mut tuples: Vec<Vec<u8>> = if count == 0 { Vec::new() } else { self.tuples(segment).await? };
    tuples.push(bytes);
    let mut slices: Vec<&[u8]> = tuples.iter().map(Vec::as_slice).collect();
    if count == 0 || crate::segment::check_tuples(size, header, &slices).is_err() {
      segment = self.allocate_segment(Data).await?;
      slices = vec![tuples.last().expect("appended tuple").as_slice()];
    }
    self.write_tuples(Data, segment, &slices).await?;
    Ok(RowVersionRef {
      table_id: self.id,
      segment,
      tuple: slices.len() - 1,
    })
  }

  /// Обновляет заголовок версии по неизменному адресу.
  pub async fn write_header(&mut self, address: RowVersionRef, header: RowVersionHeader) -> io::Result<()> {
    self.check_address(address)?;
    let mut tuples: Vec<Vec<u8>> = self.tuples(address.segment).await?;
    let tuple: &mut Vec<u8> = tuples.get_mut(address.tuple).ok_or_else(|| invalid("unknown row version"))?;
    RowVersionHeader::decode(tuple)?;
    header.write(tuple);
    RowVersionHeader::decode(tuple)?;
    let slices: Vec<&[u8]> = tuples.iter().map(Vec::as_slice).collect();
    self.write_tuples(Data, address.segment, &slices).await
  }

  /// Возвращает заголовки одного сегмента для очистки.
  pub async fn headers(&self, index: SegmentIndex) -> io::Result<Vec<RowVersionHeader>> {
    self.check_row_versions()?;
    self
      .read_segment(Data, index, |segment: Segment<'_>| {
        (0..segment.tuple_count())
          .map(|index: usize| RowVersionHeader::decode(segment.tuple(index).expect("validated tuple index")))
          .collect()
      })
      .await?
  }

  /// Возвращает число сегментов с версиями.
  pub fn segment_count(&self) -> io::Result<u64> {
    self.check_row_versions()?;
    self.line.segment_count(Data)
  }

  fn check_row_versions(&self) -> io::Result<()> {
    if !self.versioned {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "table has no row version headers"));
    }
    Ok(())
  }

  fn check_address(&self, address: RowVersionRef) -> io::Result<()> {
    self.check_row_versions()?;
    if address.table_id != self.id {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "row belongs to another table"));
    }
    Ok(())
  }

  async fn tuples(&self, segment: SegmentIndex) -> io::Result<Vec<Vec<u8>>> {
    self
      .read_segment(Data, segment, |page: Segment<'_>| {
        (0..page.tuple_count())
          .map(|index: usize| page.tuple(index).expect("validated tuple index").to_vec())
          .collect()
      })
      .await
  }
}

fn invalid(message: &'static str) -> io::Error {
  io::Error::new(io::ErrorKind::InvalidData, message)
}
