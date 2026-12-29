//! Работа с потоком записей предварительного журнала.
//!
//! Читает и меняет сегменты через зеркало, подтверждает записанные данные и управляет позицией повтора.

use db7_err::p;

use std::{
  io,
  path::{Path, PathBuf},
  sync::Arc,
};

use db7_database::validate_file_prefix;
use db7_fs::{FileMode, FileSystem, StorageFile};
use db7_segment_cache_mirror::{Pin, SegmentCacheMirror, SegmentKey};

use crate::{
  WalMeta, WalOptions, WalRecord, WalRecordRef_DATA,
  aa_wal::{HEADER_BYTES, WalRecordHeader_DATA, invalid},
  wal_meta,
};

/// Монопольно открытый предварительный журнал с одним потоком записей.
#[rustfmt::skip]
pub struct Wal {

  /// Путь к каталогу журнала относительно корня БД.
  directory: PathBuf,

  /// Общий префикс метаданных и сегментных файлов.
  prefix: String,

  /// Зеркало сегментов журнала и данных БД.
  cache: Arc<SegmentCacheMirror>,

  /// Идентификатор открытия журнала в зеркале.
  line: u64,

  /// Открытый файл метаданных, удерживающий блокировку журнала.
  lease: Arc<dyn StorageFile>,

  /// Последняя подтверждённая копия метаданных.
  meta: WalMeta,

  /// Позиция добавления, включая записи, ещё не подтверждённые на диске.
  end: WalRecordRef_DATA,

  /// Признак прерванного изменения, после которого журнал требуется переоткрыть.
  interrupted: bool,
}

impl Wal {
  /// Префикс файлов журнала по умолчанию.
  pub const DEFAULT_PREFIX: &'static str = "WL";

  /// Создаёт журнал с префиксом по умолчанию.
  pub async fn create_default(directory: impl AsRef<Path>, options: WalOptions, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    Self::create(directory, Self::DEFAULT_PREFIX, options, cache).await
  }

  /// Открывает журнал с префиксом по умолчанию.
  pub async fn open_default(directory: impl AsRef<Path>, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    Self::open(directory, Self::DEFAULT_PREFIX, cache).await
  }

  /// Создаёт WAL в каталоге БД с префиксом из её параметров.
  pub async fn create_for_database(options: WalOptions, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    let directory: PathBuf = cache.database_root()
                                  .to_path_buf();
    let prefix: String = cache.database()
                              .file_prefixes()
                              .wal_prefix
                              .clone();
    Self::create(directory, prefix, options, cache).await
  }

  /// Открывает WAL в каталоге БД с сохранённым префиксом.
  pub async fn open_for_database(cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    let directory: PathBuf = cache.database_root()
                                  .to_path_buf();
    let prefix: String = cache.database()
                              .file_prefixes()
                              .wal_prefix
                              .clone();
    Self::open(directory, prefix, cache).await
  }

  /// Создаёт пустой журнал в существующем каталоге БД и удерживает его монопольную блокировку.
  /// Возвращает ошибку при конфликте имён, недопустимых параметрах или сбое ввода-вывода.
  pub async fn create(directory: impl AsRef<Path>,
                      prefix: impl Into<String>,
                      options: WalOptions,
                      cache: Arc<SegmentCacheMirror>)
                      -> io::Result<Self> {
    options.validate(cache.segment_memory_limit_bytes())?;
    let meta: WalMeta = WalMeta { options, redo: WalRecordRef_DATA::default(), durable_end: WalRecordRef_DATA::default(), generation: 0 };
    Self::acquire(directory.as_ref(), prefix.into(), Some(meta), cache).await
  }

  /// Открывает существующий журнал и восстанавливает подтверждённую позицию добавления.
  /// Для чтения после сбоя используются только записи до подтверждённой границы.
  pub async fn open(directory: impl AsRef<Path>, prefix: impl Into<String>, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    Self::acquire(directory.as_ref(), prefix.into(), None, cache).await
  }

  #[rustfmt::skip]
  async fn acquire(directory: &Path, prefix: String, create: Option<WalMeta>, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {

    validate_file_prefix(&prefix)?;
    let directory: PathBuf = directory.to_path_buf();
    let root: PathBuf = cache.database_root()
                             .to_path_buf();
    let fs: Arc<dyn FileSystem> = cache.file_system()
                                       .clone();
    let prefix_for_io: String = prefix.clone();
    let (directory, lease, meta): (PathBuf, Box<dyn StorageFile>, WalMeta) =
      db7_fs::complete_io("операция WAL", async move {
        let directory: PathBuf = fs.canonicalize_directory(&directory).await
                                   .map_err(|error: io::Error| db7_err::with_path(p!(LH80KEFHmU), error, &directory))?;
        let relative: &Path = directory.strip_prefix(&root)
                                       .map_err(|error: std::path::StripPrefixError| {
                                         db7_err::with_parameter(
          db7_err::with_parameter(
            db7_err::reclassify(
              p!(Lj2a2j6MUS),
              db7_err::ErrorCode::WalDirectoryIsOutsideTheDatabase,
              io::ErrorKind::InvalidInput,
              "WAL directory is outside the database",
              io::Error::new(io::ErrorKind::InvalidInput, error),
            ),
            db7_err::ErrorParameter::Path { name: "path", value: directory.clone() },
          ),
          db7_err::ErrorParameter::Path { name: "database_root", value: root.clone() },
        )
                                       })?;
        let path: PathBuf = directory.join(format!("{prefix_for_io}.meta"));
        if create.is_some() {
          let stem: String = format!("{prefix_for_io}.");
          let names: Vec<std::ffi::OsString> = fs.read_dir_names(&directory).await
                                                 .map_err(|error: io::Error| db7_err::with_path(p!(jzQ72NkwcE), error, &directory))?;
          for name in names {
            if name.to_str()
                   .and_then(|name: &str| name.strip_prefix(&stem))
                   .is_some_and(|suffix: &str| {
                     !suffix.is_empty()
                     && suffix.bytes()
                              .all(|byte: u8| byte.is_ascii_digit())
                   })
            {
              return Err(db7_err::with_parameter(db7_err::new(p!(tzui2oNcBq),
                                                              db7_err::ErrorCode::WalSegmentFilesAlreadyExist,
                                                              io::ErrorKind::AlreadyExists,
                                                              "WAL segment files already exist"),
                                                 db7_err::ErrorParameter::Path { name: "path", value: directory.join(&name) }));
            }
          }
        }
        let mode: FileMode = if create.is_some() {
          FileMode::CreateNew
        } else {
          FileMode::ReadWrite
        };
        let lease: Box<dyn StorageFile> = fs.open(&path, mode).await
                                            .map_err(|error: io::Error| db7_err::with_path(p!(IaVyLD943J), error, &path))?;
        lease.try_lock().await
             .map_err(|error: io::Error| db7_err::with_path(p!(k3pz51xsRZ), error, &path))?;
        let meta: WalMeta = if let Some(meta) = create {
          wal_meta::store(lease.as_ref(), meta).await.map_err(|error: io::Error| {
                                                 db7_err::with_parameter(error,
                                                                         db7_err::ErrorParameter::Path { name: "path",
                                                                                                         value: path.clone() })
                                               })?;
          fs.sync_directory(&directory).await
            .map_err(|error: io::Error| db7_err::with_path(p!(F4HgszBQp7), error, &directory))?;
          meta
        } else {
          wal_meta::load(lease.as_ref()).await.map_err(|error: io::Error| {
                                          db7_err::with_parameter(error,
                                                                  db7_err::ErrorParameter::Path { name: "path", value: path.clone() })
                                        })?
        };
        Ok::<_, io::Error>((relative.to_path_buf(), lease, meta))
      }).await?;
    meta.options
        .validate(cache.segment_memory_limit_bytes())?;
    let line: u64 = cache.register_line();
    Ok(Self { directory, prefix, cache, line, lease: Arc::from(lease), end: meta.durable_end, meta, interrupted: false })
  }

  /// Возвращает текущие подтверждённые метаданные журнала.
  pub fn metadata(&self) -> WalMeta {
    self.meta
  }

  /// Добавляет запись и возвращает ссылку на её начало. Для подтверждения записи вызовите [`Self::sync`].
  pub async fn append(&mut self, record: &WalRecord) -> io::Result<WalRecordRef_DATA> {
    self.ensure_ready()?;
    let WalRecord::DemoBytes(payload): &WalRecord = record;
    let size: u32 = self.meta
                        .options
                        .segment_size_bytes;
    let length_bytes: u32 = u32::try_from(payload.len()).ok()
                                                        .and_then(|length: u32| length.checked_add(HEADER_BYTES as u32))
                                                        .filter(|&length: &u32| length <= size)
                                                        .ok_or_else(|| {
                                                          db7_err::with_parameters(db7_err::new(p!(J1ldMnfORN),
                                                                          db7_err::ErrorCode::WalRecordExceedsSegmentSize,
                                                                          io::ErrorKind::InvalidInput,
                                                                          "WAL record exceeds segment size"),
                                                             [db7_err::ErrorParameter::Unsigned { name: "payload_size",
                                                                                                  value: payload.len() as u64 },
                                                              db7_err::ErrorParameter::Unsigned { name: "header_size",
                                                                                                  value: HEADER_BYTES as u64 },
                                                              db7_err::ErrorParameter::Unsigned { name: "segment_size",
                                                                                                  value: size.into() }])
                                                        })?;
    let start: WalRecordRef_DATA = self.end;
    let end: WalRecordRef_DATA = start.advance(length_bytes as usize, size)?;
    let header: WalRecordHeader_DATA = WalRecordHeader_DATA { length_bytes, record_type: 1 };
    let mut bytes: Vec<u8> = Vec::with_capacity(length_bytes as usize);
    bytes.extend_from_slice(&header.encode(self.meta
                                               .options
                                               .byte_order));
    bytes.extend_from_slice(payload);

    self.interrupted = true;
    let mut position: WalRecordRef_DATA = start;
    let mut remaining: &[u8] = &bytes;
    while !remaining.is_empty() {
      let offset: usize = position.offset_in_segment as usize;
      let count: usize = remaining.len()
                                  .min(size as usize - offset);
      let key: SegmentKey = self.key(position)?;
      self.ensure_segment(&key, position.segment_index)
          .await?;
      let pin: Pin = self.cache
                         .get(&key, size as usize, &self.lease)
                         .await?;
      pin.modify(|segment: &mut [u8]| segment[offset..offset + count].copy_from_slice(&remaining[..count]))
         .await;
      drop(pin);

      remaining = &remaining[count..];
      position = position.advance(count, size)?;
    }
    self.end = end;
    self.interrupted = false;
    Ok(start)
  }

  /// Синхронизирует записи и возвращает исключающую границу подтверждённого журнала.
  /// Изменение данных БД можно публиковать после подтверждения соответствующей записи.
  #[rustfmt::skip]
  pub async fn sync(&mut self) -> io::Result<WalRecordRef_DATA> {

    self.ensure_ready()?;
    if self.meta
           .durable_end
       < self.end
    {
      self.interrupted = true;
      self.cache
          .flush_line(self.line)
          .await?;
      let directory: PathBuf = self.cache
                                   .database_root()
                                   .join(&self.directory);
      let fs: Arc<dyn FileSystem> = self.cache
                                        .file_system()
                                        .clone();
      let lease: Arc<dyn StorageFile> = self.lease
                                            .clone();
      db7_fs::complete_io("операция WAL", async move {
        let _lease: Arc<dyn StorageFile> = lease;
        fs.sync_directory(&directory).await
          .map_err(|error: io::Error| db7_err::with_path(p!(IyAIgRkIjd), error, &directory))
      }).await?;
      self.publish(self.meta
                       .redo,
                   self.end)
          .await?;
      self.interrupted = false;
    }
    Ok(self.meta
           .durable_end)
  }

  /// Считывает подтверждённую запись по WALRR и возвращает запись и позицию следующей.
  /// Возвращает `None` на подтверждённой границе журнала.
  pub async fn read_next(&self, position: WalRecordRef_DATA) -> io::Result<Option<(WalRecord, WalRecordRef_DATA)>> {
    let size: u32 = self.meta
                        .options
                        .segment_size_bytes;
    if position.offset_in_segment >= size
       || position
          > self.meta
                .durable_end
    {
      return Err(db7_err::with_parameter(db7_err::with_parameter(invalid(p!(OlQ6OiAaIa),
                                                                         db7_err::ErrorCode::WalRecordReferenceOutsideConfirmedRange,
                                                                         "WAL record reference is outside the confirmed range"),
                                                                 db7_err::ErrorParameter::Unsigned { name: "segment_index",
                                                                                                     value: position.segment_index }),
                                         db7_err::ErrorParameter::Unsigned { name: "offset",
                                                                             value: position.offset_in_segment
                                                                                            .into() }));
    }
    if position
       == self.meta
              .durable_end
    {
      return Ok(None);
    }
    let mut bytes: [u8; HEADER_BYTES] = [0; HEADER_BYTES];
    let payload_start: WalRecordRef_DATA = self.read_bytes(position, &mut bytes)
                                               .await?;
    let header: WalRecordHeader_DATA = WalRecordHeader_DATA::decode(bytes,
                                                                    self.meta
                                                                        .options
                                                                        .byte_order,
                                                                    size).map_err(|error: io::Error| with_wal_position(error, position))?;
    let payload_size: usize = header.length_bytes as usize - HEADER_BYTES;
    if payload_start.advance(payload_size, size)?
       > self.meta
             .durable_end
    {
      return Err(db7_err::with_parameters(with_wal_position(invalid(p!(KSH8cNRPT8),
                                                                    db7_err::ErrorCode::IncompleteWalRecordInConfirmedRange,
                                                                    "incomplete WAL record in confirmed range"),
                                                            position),
                                          [db7_err::ErrorParameter::Unsigned { name: "payload_size", value: payload_size as u64 },
                                           db7_err::ErrorParameter::Unsigned { name: "durable_segment_index",
                                                                               value: self.meta
                                                                                          .durable_end
                                                                                          .segment_index },
                                           db7_err::ErrorParameter::Unsigned { name: "durable_offset",
                                                                               value: self.meta
                                                                                          .durable_end
                                                                                          .offset_in_segment
                                                                                          .into() }]));
    }
    let mut payload: Vec<u8> = vec![0; payload_size];
    let next: WalRecordRef_DATA = self.read_bytes(payload_start, &mut payload)
                                      .await?;
    Ok(Some((WalRecord::DemoBytes(payload), next)))
  }

  /// Передаёт подтверждённые записи обработчику от Redo WALRR до конца журнала.
  /// При ошибке обработчика повтор останавливается без изменения Redo WALRR.
  pub async fn replay(&self, mut apply: impl FnMut(WalRecordRef_DATA, WalRecord) -> io::Result<()>) -> io::Result<()> {
    let mut position: WalRecordRef_DATA = self.meta
                                              .redo;
    while let Some((record, next)) = self.read_next(position)
                                         .await?
    {
      apply(position, record).map_err(|error: io::Error| {
                               with_wal_position(db7_err::with_operation(p!(N5Y3bzKq8w), error, "применение записи журнала"),
                                                 position)
                             })?;
      position = next;
    }
    Ok(())
  }

  /// Подтверждает журнал, синхронизирует всё зеркало и вызывает `flush_metadata` для оставшихся метаданных БД.
  /// Вызывающая сторона удерживает барьер изменений БД до завершения вызова.
  /// Опорная ссылка продвигается только после успеха обоих сбросов.
  pub async fn checkpoint(&mut self, flush_metadata: impl AsyncFnOnce() -> io::Result<()>) -> io::Result<WalRecordRef_DATA> {
    let end: WalRecordRef_DATA = self.sync()
                                     .await?;
    self.cache
        .flush_all()
        .await?;
    flush_metadata().await
                    .map_err(|error: io::Error| {
                      db7_err::with_parameters(with_wal_position(db7_err::with_operation(p!(q9wTC4xyF2), error, "сброс метаданных БД"),
                                                                 end),
                                               [db7_err::ErrorParameter::Path { name: "database_root",
                                                                                value: self.cache
                                                                                           .database_root()
                                                                                           .to_path_buf() }])
                    })?;
    if self.meta
           .redo
       < end
    {
      self.interrupted = true;
      self.publish(end, end)
          .await?;
      self.interrupted = false;
    }
    Ok(end)
  }

  fn ensure_ready(&self) -> io::Result<()> {
    if self.interrupted {
      return Err(db7_err::with_parameter(db7_err::other(p!(OoIe4yazfQ),
                                                        db7_err::ErrorCode::WalMustBeReopenedAfterAnInterruptedUpdate,
                                                        "WAL must be reopened after an interrupted update"),
                                         db7_err::ErrorParameter::Path { name: "path",
                                                                         value: self.cache
                                                                                    .database_root()
                                                                                    .join(&self.directory)
                                                                                    .join(format!("{}.meta", self.prefix)) }));
    }
    Ok(())
  }

  fn key(&self, position: WalRecordRef_DATA) -> io::Result<SegmentKey> {
    let per_file: u64 = self.meta
                            .options
                            .segment_count_on_file
                            .into();
    let size: u64 = self.meta
                        .options
                        .segment_size_bytes
                        .into();
    let file: u64 = position.segment_index / per_file;
    let offset: u64 = (position.segment_index % per_file) * size;
    offset.checked_add(size)
          .ok_or_else(|| {
            db7_err::with_parameters(with_wal_position(invalid(p!(ygBMU7U4Qs),
                                                               db7_err::ErrorCode::WalFileOffsetOverflow,
                                                               "WAL file offset overflow"),
                                                       position),
                                     [db7_err::ErrorParameter::Unsigned { name: "file_index", value: file },
                                      db7_err::ErrorParameter::Unsigned { name: "offset", value: offset },
                                      db7_err::ErrorParameter::Unsigned { name: "segment_size", value: size }])
          })?;
    Ok(SegmentKey { line: self.line,
                    path: self.directory
                              .join(format!("{}.{file}", self.prefix)),
                    offset })
  }

  #[rustfmt::skip]
  async fn ensure_segment(&self, key: &SegmentKey, segment_index: u64) -> io::Result<()> {

    let path: PathBuf = self.cache
                            .database_root()
                            .join(&key.path);
    let fs: Arc<dyn FileSystem> = self.cache
                                      .file_system()
                                      .clone();
    let lease: Arc<dyn StorageFile> = self.lease
                                          .clone();
    let offset: u64 = key.offset;
    let end: u64 = offset
                   + u64::from(self.meta
                                   .options
                                   .segment_size_bytes);
    let confirmed_bytes: u64 = if segment_index
                                  == self.meta
                                         .durable_end
                                         .segment_index
    {
      self.meta
          .durable_end
          .offset_in_segment
          .into()
    } else {
      0
    };
    db7_fs::complete_io("операция WAL", async move {
      let _lease: Arc<dyn StorageFile> = lease;
      let file: Box<dyn StorageFile> = fs.open(&path, FileMode::CreateIfMissing).await
                                         .map_err(|error: io::Error| db7_err::with_path(p!(P2Qa3h088Z), error, &path))?;
      let len: u64 = file.size_bytes().await
                         .map_err(|error: io::Error| db7_err::with_path(p!(hz82Bxr6Mt), error, &path))?;
      if len < offset + confirmed_bytes {
        return Err(db7_err::with_parameters(invalid(p!(KIaGS5rDRc),
                                                    db7_err::ErrorCode::MissingWalSegmentBeforeAppendPosition,
                                                    "missing WAL segment before append position"),
                                            [db7_err::ErrorParameter::Path { name: "path", value: path.clone() },
                                             db7_err::ErrorParameter::Unsigned { name: "actual_size", value: len },
                                             db7_err::ErrorParameter::Unsigned { name: "segment_offset", value: offset },
                                             db7_err::ErrorParameter::Unsigned { name: "confirmed_bytes", value: confirmed_bytes }]));
      }
      if len < end {
        file.set_len(end).await
            .map_err(|error: io::Error| {
              db7_err::with_parameter(db7_err::with_path(p!(DKSCKU7P51), error, &path),
                                      db7_err::ErrorParameter::Unsigned { name: "length", value: end })
            })?;
        file.sync_all().await
            .map_err(|error: io::Error| db7_err::with_path(p!(cPm0EPlNkF), error, &path))?;
      }
      Ok(())
    }).await
  }

  async fn read_bytes(&self, mut position: WalRecordRef_DATA, mut bytes: &mut [u8]) -> io::Result<WalRecordRef_DATA> {
    let size: u32 = self.meta
                        .options
                        .segment_size_bytes;
    let end: WalRecordRef_DATA = position.advance(bytes.len(), size)?;
    if end
       > self.meta
             .durable_end
    {
      return Err(db7_err::with_parameters(with_wal_position(invalid(p!(KVmJmQ2pOW),
                                                                    db7_err::ErrorCode::IncompleteWalRecordInConfirmedRange,
                                                                    "incomplete WAL record in confirmed range"),
                                                            position),
                                          [db7_err::ErrorParameter::Unsigned { name: "requested_size", value: bytes.len() as u64 },
                                           db7_err::ErrorParameter::Unsigned { name: "durable_segment_index",
                                                                               value: self.meta
                                                                                          .durable_end
                                                                                          .segment_index },
                                           db7_err::ErrorParameter::Unsigned { name: "durable_offset",
                                                                               value: self.meta
                                                                                          .durable_end
                                                                                          .offset_in_segment
                                                                                          .into() }]));
    }
    while !bytes.is_empty() {
      let offset: usize = position.offset_in_segment as usize;
      let count: usize = bytes.len()
                              .min(size as usize - offset);
      let pin: Pin = self.cache
                         .get(&self.key(position)?, size as usize, &self.lease)
                         .await?;
      pin.read(|segment: &[u8]| bytes[..count].copy_from_slice(&segment[offset..offset + count]))
         .await;
      drop(pin);

      bytes = &mut bytes[count..];
      position = position.advance(count, size)?;
    }
    Ok(end)
  }

  #[rustfmt::skip]
  async fn publish(&mut self, redo: WalRecordRef_DATA, durable_end: WalRecordRef_DATA) -> io::Result<()> {

    let generation: u64 = self.meta
                              .generation
                              .checked_add(1)
                              .ok_or_else(|| {
                                db7_err::with_parameter(invalid(p!(zkiBevJcKx),
                                                                db7_err::ErrorCode::WalMetadataGenerationExhausted,
                                                                "WAL metadata generation exhausted"),
                                                        db7_err::ErrorParameter::Unsigned { name: "generation",
                                                                                            value: self.meta
                                                                                                       .generation })
                              })?;
    let meta: WalMeta = WalMeta { redo, durable_end, generation, ..self.meta };
    let lease: Arc<dyn StorageFile> = self.lease
                                          .clone();
    let metadata_path: PathBuf = self.cache
                                     .database_root()
                                     .join(&self.directory)
                                     .join(format!("{}.meta", self.prefix));
    db7_fs::complete_io("операция WAL", async move {
      wal_meta::store(lease.as_ref(), meta).await.map_err(|error: io::Error| {
                                             db7_err::with_parameter(error,
                                                                     db7_err::ErrorParameter::Path { name: "path", value: metadata_path })
                                           })
    }).await?;
    self.meta = meta;
    Ok(())
  }
}

impl Drop for Wal {
  fn drop(&mut self) {
    self.cache
        .discard_line(self.line);
  }
}

fn with_wal_position(error: io::Error, position: WalRecordRef_DATA) -> io::Error {
  db7_err::with_parameters(error,
                           [db7_err::ErrorParameter::Unsigned { name: "segment_index", value: position.segment_index },
                            db7_err::ErrorParameter::Unsigned { name: "record_offset",
                                                                value: position.offset_in_segment
                                                                               .into() }])
}

#[cfg(test)]
#[path = "wal_aatst.rs"]
mod tests;
