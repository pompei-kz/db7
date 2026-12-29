//! Раскладка линии данных физической таблицы.
//!
//! Задаёт отдельные наборы сегментных файлов для основных данных и аппендикса и предоставляет операции с ними.

use db7_err::p;

use std::{
  io,
  path::{Path, PathBuf},
  sync::Arc,
};

use db7_common::ByteOrder;
use db7_fs::{FileMode, FileSystem, StorageFile};
use db7_tr::TransactionShortId;

use crate::{
  DataLine, DataLineId, DataLineLayout, LineOptions, PhysicalTableSegmentSet::Data, RowVersionHeader_DATA, RowVersionRef, Segment,
  SegmentCacheMirror, SegmentIndex, aa_row_version::RowVersionHeader_SIZE_BYTES,
};

const VERSION_MARKER: &[u8] = b"DB7V\x02";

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

  fn file_prefix(id: DataLineId, set: Self::SegmentSet) -> String {
    match set {
      PhysicalTableSegmentSet::Data => format!("{id}."),
      PhysicalTableSegmentSet::Appendix => format!("{id}.appendix."),
    }
  }
}

/// Хранилище сегментов данных и аппендикса физической таблицы.
#[rustfmt::skip]
pub struct PhysicalTable {

  /// Идентификатор физической линии и таблицы.
  id: DataLineId,

  /// Кортежи набора DATA содержат транзакционные заголовки.
  versioned: bool,

  /// Открытая линия физической таблицы с наборами сегментов данных и аппендикса.
  line: DataLine<PhysicalTableLayout>,
}

impl PhysicalTable {
  /// Создаёт физическую таблицу с заголовками версий кортежей.
  #[rustfmt::skip]
  pub async fn create(directory: impl AsRef<Path>,
                      id: DataLineId,
                      options: LineOptions,
                      cache: Arc<SegmentCacheMirror>)
                      -> io::Result<Self> {

    let line: DataLine<PhysicalTableLayout> = DataLine::create(directory, id, options, cache.clone()).await?;
    let path: PathBuf = line.structure_path()
                            .with_extension("versions");
    let fs: Arc<dyn FileSystem> = cache.file_system()
                                       .clone();

    db7_fs::complete_io("операция физической таблицы", async move {
      let file: Box<dyn StorageFile> = fs.open(&path, FileMode::CreateNew).await
                                         .map_err(|error: io::Error| db7_err::with_path(p!(gA8NIvGTQw), error, &path))?;

      file.write_all_at(0, VERSION_MARKER.to_vec()).await
          .map_err(|error: io::Error| db7_err::with_path(p!(iHkzY3aJQO), error, &path))?;

      file.sync_all().await
          .map_err(|error: io::Error| db7_err::with_path(p!(K4B9sj7txR), error, &path))?;

      fs.sync_directory(path.parent()
                            .expect("table directory")).await
        .map_err(|error: io::Error| {
          db7_err::with_path(p!(Qy9IZkxb9X),
                             error,
                             path.parent()
                                 .expect("table directory"))
        })
    }).await?;

    Ok(Self { id, versioned: true, line })
  }

  /// Открывает существующую физическую таблицу монопольно, проверяет её тип и списки свободных сегментов.
  /// Определяет наличие заголовков версий по маркеру формата.
  /// Условия и ошибки описаны в [`DataLine::open`].
  #[rustfmt::skip]
  pub async fn open(directory: impl AsRef<Path>, id: DataLineId, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {

    let line: DataLine<PhysicalTableLayout> = DataLine::open(directory, id, cache.clone()).await?;
    let path: PathBuf = line.structure_path()
                            .with_extension("versions");
    let fs: Arc<dyn FileSystem> = cache.file_system()
                                       .clone();
    let versioned: bool = db7_fs::complete_io("операция физической таблицы", async move {
                            let file: Box<dyn StorageFile> =
                              match fs.open(&path, FileMode::Read).await
                                      .map_err(|error: io::Error| db7_err::with_path(p!(V26kiyuMj3), error, &path))
                              {
                                Ok(file) => file,
                                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
                                Err(error) => return Err(error),
                              };
                            let bytes: Vec<u8> = file.read_exact_at(0, vec![0; 5]).await
                                .map_err(|error: io::Error| db7_err::with_path(p!(MuIxJ4szxB), error, &path))?;
                            let file_size: Option<u64> = if bytes == VERSION_MARKER {
                              Some(file.size_bytes().await
                                       .map_err(|error: io::Error| db7_err::with_path(p!(h5VecqOylM), error, &path))?)
                            } else {
                              None
                            };
                            if file_size != Some(bytes.len() as u64) {
                              let mut parameters: Vec<db7_err::ErrorParameter> =
                                vec![db7_err::ErrorParameter::Path { name: "path", value: path },
                                     db7_err::ErrorParameter::Unsigned { name: "expected_size", value: bytes.len() as u64 },
                                     db7_err::ErrorParameter::Text { name: "actual_marker", value: format!("{bytes:02x?}") },];
                              if let Some(size) = file_size {
                                parameters.push(db7_err::ErrorParameter::Unsigned { name: "actual_size", value: size });
                              }
                              return Err(db7_err::with_parameters(invalid(p!(GifehV4SQc),
                                                                          db7_err::ErrorCode::InvalidRowVersionFormatMarker,
                                                                          "invalid row version format marker"),
                                                                  parameters));
                            }
                            Ok(true)
                          }).await?;
    Ok(Self { id, versioned, line })
  }

  /// Возвращает идентификатор таблицы, равный идентификатору физической линии.
  pub fn id(&self) -> DataLineId {
    self.id
  }

  /// Указывает, содержат ли кортежи таблицы заголовки версий.
  pub fn has_row_versions(&self) -> bool {
    self.versioned
  }

  /// Возвращает зеркало, обслуживающее сегменты таблицы.
  pub fn segment_cache(&self) -> &Arc<SegmentCacheMirror> {
    self.line
        .segment_cache()
  }

  /// Возвращает ссылку на открытую линию таблицы.
  pub fn line(&self) -> &DataLine<PhysicalTableLayout> {
    &self.line
  }

  /// Возвращает путь к файлу описания колонок `<id>.struct` этой таблицы.
  pub fn structure_path(&self) -> PathBuf {
    self.line
        .structure_path()
  }

  /// Выделяет пустой сегмент в выбранном наборе таблицы и возвращает его индекс.
  /// Сначала используются свободные сегменты этого набора. См. [`DataLine::allocate_segment`].
  pub async fn allocate_segment(&mut self, set: PhysicalTableSegmentSet) -> io::Result<SegmentIndex> {
    self.line
        .allocate_segment(set)
        .await
  }

  /// Читает выделенный сегмент выбранного набора через кеш и вызывает `read` с представлением сегмента.
  /// Ошибки описаны в [`DataLine::read_segment`].
  pub async fn read_segment<T>(&self,
                               set: PhysicalTableSegmentSet,
                               index: SegmentIndex,
                               read: impl FnOnce(Segment<'_>) -> T)
                               -> io::Result<T> {
    self.line
        .read_segment_slots(set, index, self.versioned && set == Data, read)
        .await
  }

  /// Заменяет содержимое выделенного сегмента готовыми байтами кортежей.
  /// Ограничения и ошибки описаны в [`DataLine::write_tuples`].
  pub async fn write_tuples(&mut self, set: PhysicalTableSegmentSet, index: SegmentIndex, tuples: &[&[u8]]) -> io::Result<()> {
    self.line
        .write_tuple_slots(set, index, tuples, self.versioned && set == Data)
        .await
  }

  /// Возвращает пустой сегмент в список свободных сегментов выбранного набора.
  /// Перед вызовом нужно удалить все действующие ссылки на сегмент. См. [`DataLine::release_segment`].
  pub async fn release_segment(&mut self, set: PhysicalTableSegmentSet, index: SegmentIndex) -> io::Result<()> {
    self.line
        .release_segment(set, index)
        .await
  }

  /// Сохраняет изменённые сегменты обоих наборов таблицы.
  /// Если запись завершилась ошибкой, возвращает её вызывающей стороне.
  pub async fn flush(&mut self) -> io::Result<()> {
    self.line
        .flush()
        .await
  }

  /// Читает заголовок и тело версии по её адресу.
  pub async fn read(&self, address: RowVersionRef) -> io::Result<(RowVersionHeader_DATA, Vec<u8>)> {
    self.read_slot(address)
        .await?
        .ok_or_else(|| {
          with_row_address(invalid(p!(RzE3NJEae8),
                                   db7_err::ErrorCode::RowVersionSlotIsEmpty,
                                   "row version slot is empty"),
                           address)
        })
  }

  /// Читает версию по адресу. Пустой слот возвращает `None`.
  pub async fn read_slot(&self, address: RowVersionRef) -> io::Result<Option<(RowVersionHeader_DATA, Vec<u8>)>> {
    self.check_address(address)?;
    let order: ByteOrder = self.line
                               .metadata()
                               .data_byte_order;
    self.read_segment(Data, address.segment, |segment: Segment<'_>| {
          if address.tuple_index >= segment.tuple_count() {
            return Err(with_row_address(invalid(p!(y8iaUaPxqB), db7_err::ErrorCode::UnknownRowVersion, "unknown row version"),
                                        address));
          }
          segment.tuple(address.tuple_index)
                 .map(|bytes: &[u8]| Ok((RowVersionHeader_DATA::decode(bytes, order)?, bytes[RowVersionHeader_SIZE_BYTES..].to_vec())))
                 .transpose()
        })
        .await?
  }

  /// Добавляет версию и возвращает её постоянный адрес.
  pub async fn append(&mut self, creator: TransactionShortId, body: &[u8]) -> io::Result<RowVersionRef> {
    self.check_row_versions()?;
    let meta: crate::DataLineMeta = self.line
                                        .metadata();
    let mut bytes: Vec<u8> = vec![0; RowVersionHeader_SIZE_BYTES];
    RowVersionHeader_DATA::new(creator).write(&mut bytes, meta.data_byte_order);
    bytes.extend_from_slice(body);
    let size: usize = meta.segment_size_bytes as usize;
    let header: usize = meta.segment_header_size_bytes as usize;
    crate::segment::check_tuples(size, header, &[&bytes], false)?;

    let count: u64 = self.line
                         .segment_count(Data)?;
    let mut segment: SegmentIndex = SegmentIndex(count.saturating_sub(1));
    let mut tuples: Vec<Vec<u8>> = if count == 0 {
      Vec::new()
    } else {
      self.tuples(segment)
          .await?
    };
    tuples.push(bytes);
    let mut slices: Vec<&[u8]> = tuples.iter()
                                       .map(Vec::as_slice)
                                       .collect();
    if count == 0 || crate::segment::check_tuples(size, header, &slices, true).is_err() {
      segment = self.allocate_segment(Data)
                    .await?;
      slices = vec![tuples.last()
                          .expect("appended tuple")
                          .as_slice()];
    }
    self.write_tuples(Data, segment, &slices)
        .await?;
    Ok(RowVersionRef { data_line_id: self.id, segment, tuple_index: slices.len() - 1 })
  }

  /// Обновляет заголовок версии по неизменному адресу.
  pub async fn write_header(&mut self, address: RowVersionRef, header: RowVersionHeader_DATA) -> io::Result<()> {
    self.check_address(address)?;
    let mut tuples: Vec<Vec<u8>> = self.tuples(address.segment)
                                       .await?;
    let tuple: &mut Vec<u8> =
      tuples.get_mut(address.tuple_index)
            .ok_or_else(|| {
              with_row_address(invalid(p!(gsrIMz8KGp), db7_err::ErrorCode::UnknownRowVersion, "unknown row version"),
                               address)
            })?;
    let order: ByteOrder = self.line
                               .metadata()
                               .data_byte_order;
    RowVersionHeader_DATA::decode(tuple, order)?;
    header.write(tuple, order);
    RowVersionHeader_DATA::decode(tuple, order)?;
    let slices: Vec<&[u8]> = tuples.iter()
                                   .map(Vec::as_slice)
                                   .collect();
    self.write_tuples(Data, address.segment, &slices)
        .await
  }

  /// Возвращает заголовки одного сегмента для очистки.
  pub async fn headers(&self, index: SegmentIndex) -> io::Result<Vec<Option<RowVersionHeader_DATA>>> {
    self.check_row_versions()?;
    let order: ByteOrder = self.line
                               .metadata()
                               .data_byte_order;
    self.read_segment(Data, index, |segment: Segment<'_>| {
          (0..segment.tuple_count()).map(|index: usize| {
                                      segment.tuple(index)
                                             .map(|bytes: &[u8]| RowVersionHeader_DATA::decode(bytes, order))
                                             .transpose()
                                    })
                                    .collect()
        })
        .await?
  }

  /// Удаляет кортеж из сегмента, сохраняя индекс слота.
  /// Вызывающий подтверждает, что версия окончательно невидима для всех снимков.
  pub async fn remove_version(&mut self, address: RowVersionRef) -> io::Result<()> {
    self.check_address(address)?;
    let mut tuples: Vec<Vec<u8>> = self.tuples(address.segment)
                                       .await?;
    let tuple: &mut Vec<u8> =
      tuples.get_mut(address.tuple_index)
            .ok_or_else(|| {
              with_row_address(invalid(p!(DFCDKyVwSu), db7_err::ErrorCode::UnknownRowVersion, "unknown row version"),
                               address)
            })?;
    tuple.clear();
    let slices: Vec<&[u8]> = tuples.iter()
                                   .map(Vec::as_slice)
                                   .collect();
    self.write_tuples(Data, address.segment, &slices)
        .await
  }

  /// Возвращает число сегментов с версиями.
  pub fn segment_count(&self) -> io::Result<u64> {
    self.check_row_versions()?;
    self.line
        .segment_count(Data)
  }

  fn check_row_versions(&self) -> io::Result<()> {
    if !self.versioned {
      return Err(db7_err::with_parameter(db7_err::new(p!(m5VZKFLEi6),
                                                      db7_err::ErrorCode::TableHasNoRowVersionHeaders,
                                                      io::ErrorKind::InvalidInput,
                                                      "table has no row version headers"),
                                         db7_err::ErrorParameter::Unsigned { name: "table_id",
                                                                             value: self.id
                                                                                        .get()
                                                                                        .into() }));
    }
    Ok(())
  }

  fn check_address(&self, address: RowVersionRef) -> io::Result<()> {
    self.check_row_versions()?;
    if address.data_line_id != self.id {
      return Err(with_row_address(db7_err::with_parameter(db7_err::new(p!(BSaYbBR0W6),
                                                                       db7_err::ErrorCode::RowBelongsToAnotherTable,
                                                                       io::ErrorKind::InvalidInput,
                                                                       "row belongs to another table"),
                                                          db7_err::ErrorParameter::Unsigned { name: "expected_table_id",
                                                                                              value: self.id
                                                                                                         .get()
                                                                                                         .into() }),
                                  address));
    }
    Ok(())
  }

  async fn tuples(&self, segment: SegmentIndex) -> io::Result<Vec<Vec<u8>>> {
    self.read_segment(Data, segment, |page: Segment<'_>| {
          (0..page.tuple_count()).map(|index: usize| {
                                   page.tuple(index)
                                       .unwrap_or_default()
                                       .to_vec()
                                 })
                                 .collect()
        })
        .await
  }
}

fn invalid(place_id: db7_err::PlaceId, code: db7_err::ErrorCode, message: &'static str) -> io::Error {
  db7_err::new(place_id, code, io::ErrorKind::InvalidData, message)
}

fn with_row_address(error: io::Error, address: RowVersionRef) -> io::Error {
  db7_err::with_parameters(error,
                           [db7_err::ErrorParameter::Unsigned { name: "table_id",
                                                                value: address.data_line_id
                                                                              .get()
                                                                              .into() },
                            db7_err::ErrorParameter::Unsigned { name: "segment_index",
                                                                value: address.segment
                                                                              .0 },
                            db7_err::ErrorParameter::Unsigned { name: "tuple_index", value: address.tuple_index as u64 }])
}

#[cfg(test)]
#[path = "data_line_physical_table_aatst.rs"]
mod tests;
