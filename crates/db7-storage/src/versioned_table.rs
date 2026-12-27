//! Версии кортежей физической таблицы.
//!
//! Хранит транзакционные заголовки перед значениями колонок и сохраняет адреса кортежей при изменениях.

use std::{
  io,
  path::{Path, PathBuf},
  sync::Arc,
};

use db7_fs::{FileMode, FileSystem, StorageFile};
use db7_tr::TransactionShortId;

use crate::{LineOptions, PhysicalTable, PhysicalTableSegmentSet::Data, Segment, SegmentCacheMirror, SegmentIndex};

const HEADER_BYTES: usize = 9;
const FROZEN: u8 = 1;
const MARKER: &[u8] = b"DB7V\x01";

/// Адрес версии строки в наборе DATA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowVersionRef {
  /// Идентификатор линии физической таблицы.
  pub table_id: u32,

  /// Индекс сегмента в наборе DATA.
  pub segment: SegmentIndex,

  /// Индекс кортежа в сегменте.
  pub tuple: usize,
}

/// Поля транзакционного заголовка кортежа.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowVersionHeader {
  /// ID создателя или служебное значение окончательного исхода.
  pub created_by_transaction_id: u32,

  /// ID удаления, ноль для отсутствия и единица для окончательного удаления.
  pub invalidated_by_transaction_id: u32,

  /// Создание зафиксировано и предшествует всем снимкам.
  pub created_by_transaction_id_frozen: bool,
}

impl RowVersionHeader {
  /// Создаёт заголовок новой версии.
  pub fn new(creator: TransactionShortId) -> Self {
    Self {
      created_by_transaction_id: creator.get(),
      invalidated_by_transaction_id: 0,
      created_by_transaction_id_frozen: false,
    }
  }

  fn decode(bytes: &[u8]) -> io::Result<Self> {
    if bytes.len() < HEADER_BYTES || bytes[8] & !FROZEN != 0 {
      return Err(invalid("invalid row version header"));
    }
    let creator: u32 = u32::from_le_bytes(bytes[..4].try_into().unwrap());
    let frozen: bool = bytes[8] & FROZEN != 0;
    if creator == 0 || (frozen && creator != 2) {
      return Err(invalid("invalid row creator"));
    }
    Ok(Self {
      created_by_transaction_id: creator,
      invalidated_by_transaction_id: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
      created_by_transaction_id_frozen: frozen,
    })
  }

  fn write(self, bytes: &mut [u8]) {
    bytes[..4].copy_from_slice(&self.created_by_transaction_id.to_le_bytes());
    bytes[4..8].copy_from_slice(&self.invalidated_by_transaction_id.to_le_bytes());
    bytes[8] = u8::from(self.created_by_transaction_id_frozen);
  }
}

/// Физическая таблица с транзакционными заголовками версий.
pub struct VersionedTable {
  /// Идентификатор линии.
  id: u32,

  /// Открытая физическая таблица.
  table: PhysicalTable,
}

impl VersionedTable {
  /// Создаёт физическую таблицу и отдельный маркер формата версий.
  pub async fn create(directory: impl AsRef<Path>, id: u32, options: LineOptions, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    let table: PhysicalTable = PhysicalTable::create(directory, id, options, cache.clone()).await?;
    let path: PathBuf = table.structure_path().with_extension("versions");
    let fs: Arc<dyn FileSystem> = cache.file_system().clone();
    blocking::unblock(move || {
      let file: Box<dyn StorageFile> = fs.open(&path, FileMode::CreateNew)?;
      file.write_all_at(0, MARKER)?;
      file.sync_all()?;
      fs.sync_directory(path.parent().expect("table directory"))
    })
    .await?;
    Ok(Self { id, table })
  }

  /// Открывает таблицу с существующим маркером формата версий.
  pub async fn open(directory: impl AsRef<Path>, id: u32, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    let table: PhysicalTable = PhysicalTable::open(directory, id, cache.clone()).await?;
    let path: PathBuf = table.structure_path().with_extension("versions");
    let fs: Arc<dyn FileSystem> = cache.file_system().clone();
    blocking::unblock(move || {
      let file: Box<dyn StorageFile> = fs.open(&path, FileMode::Read)?;
      let mut bytes: [u8; 5] = [0; 5];
      file.read_exact_at(0, &mut bytes)?;
      if bytes != MARKER || file.size_bytes()? != bytes.len() as u64 {
        return Err(invalid("invalid row version format marker"));
      }
      Ok(())
    })
    .await?;
    Ok(Self { id, table })
  }

  /// Возвращает зеркало, обслуживающее сегменты таблицы.
  pub fn segment_cache(&self) -> &Arc<SegmentCacheMirror> {
    self.table.line().segment_cache()
  }

  /// Возвращает идентификатор линии.
  pub fn id(&self) -> u32 {
    self.id
  }

  /// Читает заголовок и тело версии по её адресу.
  pub async fn read(&self, address: RowVersionRef) -> io::Result<(RowVersionHeader, Vec<u8>)> {
    self.check_address(address)?;
    self
      .table
      .read_segment(Data, address.segment, |segment: Segment<'_>| {
        let bytes: &[u8] = segment.tuple(address.tuple).ok_or_else(|| invalid("unknown row version"))?;
        Ok((RowVersionHeader::decode(bytes)?, bytes[HEADER_BYTES..].to_vec()))
      })
      .await?
  }

  /// Добавляет версию и возвращает её постоянный адрес.
  pub async fn append(&mut self, creator: TransactionShortId, body: &[u8]) -> io::Result<RowVersionRef> {
    let meta: crate::DataLineMeta = self.table.line().metadata();
    let mut bytes: Vec<u8> = vec![0; HEADER_BYTES];
    RowVersionHeader::new(creator).write(&mut bytes);
    bytes.extend_from_slice(body);
    let size: usize = meta.segment_size_bytes as usize;
    let header: usize = meta.segment_header_size_bytes as usize;
    crate::segment::check_tuples(size, header, &[&bytes])?;

    let count: u64 = self.table.line().segment_count(Data)?;
    let mut segment: SegmentIndex = SegmentIndex(count.saturating_sub(1));
    let mut tuples: Vec<Vec<u8>> = if count == 0 { Vec::new() } else { self.tuples(segment).await? };
    tuples.push(bytes);
    let mut slices: Vec<&[u8]> = tuples.iter().map(Vec::as_slice).collect();
    if count == 0 || crate::segment::check_tuples(size, header, &slices).is_err() {
      segment = self.table.allocate_segment(Data).await?;
      slices = vec![tuples.last().expect("appended tuple").as_slice()];
    }
    self.table.write_tuples(Data, segment, &slices).await?;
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
    self.table.write_tuples(Data, address.segment, &slices).await
  }

  /// Возвращает заголовки одного сегмента для очистки.
  pub async fn headers(&self, index: SegmentIndex) -> io::Result<Vec<RowVersionHeader>> {
    self
      .table
      .read_segment(Data, index, |segment: Segment<'_>| {
        (0..segment.tuple_count())
          .map(|index: usize| RowVersionHeader::decode(segment.tuple(index).expect("validated tuple index")))
          .collect()
      })
      .await?
  }

  /// Возвращает число сегментов с версиями.
  pub fn segment_count(&self) -> io::Result<u64> {
    self.table.line().segment_count(Data)
  }

  /// Синхронизирует изменённые версии.
  pub async fn flush(&mut self) -> io::Result<()> {
    self.table.flush().await
  }

  fn check_address(&self, address: RowVersionRef) -> io::Result<()> {
    if address.table_id != self.id {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "row belongs to another table"));
    }
    Ok(())
  }

  async fn tuples(&self, segment: SegmentIndex) -> io::Result<Vec<Vec<u8>>> {
    self
      .table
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
