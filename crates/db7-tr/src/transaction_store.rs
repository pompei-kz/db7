//! Сегментное хранилище транзакций.
//!
//! Управляет выдачей идентификаторов, состояниями и родителями через общее зеркало сегментов.

use std::{io, path::PathBuf, sync::Arc};

use db7_database::{Database, TransactionCursor};
use db7_fs::{FileMode, FileSystem, StorageFile};
use db7_segment_cache_mirror::{Pin, SegmentCacheMirror, SegmentKey};

use crate::{
  TransactionFullId, TransactionOptions, TransactionShortId, TransactionState,
  transaction_meta::{self, TransactionMeta},
};

/// Четыре двухбитных состояния в одном байте сегмента.
#[bitfield_struct::bitfield(u8)]
#[derive(bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct TransactionState_FLAGS {

  /// Первая пара битов.
  #[bits(2)]
  first: u8,

  /// Вторая пара битов.
  #[bits(2)]
  second: u8,

  /// Третья пара битов.
  #[bits(2)]
  third: u8,

  /// Четвёртая пара битов.
  #[bits(2)]
  fourth: u8,
}

impl TransactionState_FLAGS {
  fn state(self, index: u32) -> TransactionState {
    TransactionState::from_bits(match index {
      0 => self.first(),
      1 => self.second(),
      2 => self.third(),
      _ => self.fourth(),
    })
  }

  fn with_state(self, index: u32, state: TransactionState) -> Self {
    match index {
      0 => self.with_first(state as u8),
      1 => self.with_second(state as u8),
      2 => self.with_third(state as u8),
      _ => self.with_fourth(state as u8),
    }
  }
}

/// Монопольно открытое хранилище состояний и родительских ссылок.
#[rustfmt::skip]
pub struct TransactionStore {

  /// Общее зеркало и параметры БД.
  cache: Arc<SegmentCacheMirror>,

  /// Идентификатор данного открытия в зеркале.
  line: u64,

  /// Заблокированный файл метаданных, удерживающий владение сегментами в кеше.
  lease: Arc<dyn StorageFile>,

  /// Файл БД с долговечной позицией выдачи.
  cursor_file: Arc<dyn StorageFile>,

  /// Допускает сохранившиеся ID предыдущей эпохи.
  overlapping: bool,

  /// Последние подтверждённые метаданные.
  meta: TransactionMeta,

  /// Незавершённая операция, после которой требуется переоткрытие.
  interrupted: bool,
}

impl TransactionStore {
  /// Создаёт пустое хранилище в корне БД, используя её настроенный префикс.
  pub async fn create(cache: Arc<SegmentCacheMirror>, options: TransactionOptions) -> io::Result<Self> {
    options.validate(cache.segment_memory_limit_bytes())?;
    let meta: TransactionMeta = TransactionMeta {
      options,
      epoch: 0,
      last: None,
      generation: 0,
    };
    Self::acquire(cache, Some(meta)).await
  }

  /// Монопольно открывает хранилище по префиксу из параметров БД.
  pub async fn open(cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    Self::acquire(cache, None).await
  }

  async fn acquire(cache: Arc<SegmentCacheMirror>, create: Option<TransactionMeta>) -> io::Result<Self> {
    let fs: Arc<dyn FileSystem> = cache.file_system().clone();
    let root: PathBuf = cache.database_root().to_path_buf();
    let prefix: String = cache.database().file_prefixes().transaction_prefix.clone();
    let (lease, cursor_file, meta, overlapping): (Box<dyn StorageFile>, Box<dyn StorageFile>, TransactionMeta, bool) =
      blocking::unblock(move || {
        let path: PathBuf = root.join(format!("{prefix}.meta"));
        if create.is_some() {
          let states: String = format!("{prefix}.state.");
          let parents: String = format!("{prefix}.parent.");
          for name in fs.read_dir_names(&root)? {
            if name
              .to_str()
              .is_some_and(|name: &str| name.starts_with(&states) || name.starts_with(&parents))
            {
              return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "transaction segment files already exist",
              ));
            }
          }
        }
        let mode: FileMode = if create.is_some() {
          FileMode::CreateNew
        } else {
          FileMode::ReadWrite
        };
        let lease: Box<dyn StorageFile> = fs.open(&path, mode)?;
        lease.try_lock()?;
        let mut meta: TransactionMeta = if let Some(meta) = create {
          transaction_meta::store(lease.as_ref(), meta)?;
          fs.sync_directory(&root)?;
          meta
        } else {
          transaction_meta::load(lease.as_ref())?
        };
        let cursor_path: PathBuf = root.join("db.meta");
        let cursor_file: Box<dyn StorageFile> = match fs.open(&cursor_path, FileMode::ReadWrite) {
          Ok(file) => file,
          Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Database::create(
              &root,
              db7_database::DatabaseFilePrefixes {
                transaction_prefix: prefix.clone(),
                ..db7_database::DatabaseFilePrefixes::default()
              },
              fs.as_ref(),
            )?;
            fs.open(&cursor_path, FileMode::ReadWrite)?
          }
          Err(error) => return Err(error),
        };
        cursor_file.try_lock()?;
        let cursor: TransactionCursor = match TransactionCursor::load(cursor_file.as_ref())? {
          Some(cursor) if create.is_none() => cursor,
          Some(_) => return Err(invalid("transaction cursor already exists")),
          None if cursor_file.size_bytes()? <= 37 => {
            let cursor: TransactionCursor = TransactionCursor {
              epoch: meta.epoch,
              last: meta.last.map_or(0, TransactionShortId::get),
              overlapping: false,
              generation: 0,
            };
            cursor.store(cursor_file.as_ref())?;
            cursor
          }
          None => return Err(invalid("no valid transaction cursor in database metadata")),
        };
        meta.epoch = cursor.epoch;
        meta.last = TransactionShortId::new(cursor.last);
        meta.generation = cursor.generation;
        Ok::<_, io::Error>((lease, cursor_file, meta, cursor.overlapping))
      })
      .await?;
    meta.options.validate(cache.segment_memory_limit_bytes())?;
    let line: u64 = cache.register_line();
    Ok(Self {
      cache,
      line,
      lease: Arc::from(lease),
      cursor_file: Arc::from(cursor_file),
      overlapping,
      meta,
      interrupted: false,
    })
  }

  /// Возвращает общее зеркало открытого хранилища.
  pub fn segment_cache(&self) -> &Arc<SegmentCacheMirror> {
    &self.cache
  }

  /// Возвращает параметры раскладки сегментных файлов.
  pub fn options(&self) -> TransactionOptions {
    self.meta.options
  }

  /// Возвращает текущую эпоху выдачи идентификаторов.
  pub fn epoch(&self) -> u32 {
    self.meta.epoch
  }

  /// Возвращает последнюю выданную позицию для снимка.
  pub fn last_issued_transaction_id(&self) -> Option<TransactionShortId> {
    self
      .meta
      .last
      .or_else(|| self.overlapping.then(|| TransactionShortId::new(u32::MAX).unwrap()))
  }

  /// Указывает, что верхние ID предыдущей эпохи ещё доступны.
  pub fn overlapping(&self) -> bool {
    self.overlapping
  }

  /// Возвращает следующий короткий ID, если диапазон эпохи ещё не исчерпан.
  pub fn next_short_id(&self) -> Option<TransactionShortId> {
    self
      .meta
      .last
      .map_or(0, TransactionShortId::get)
      .checked_add(1)
      .and_then(TransactionShortId::new)
  }

  /// Выдаёт короткий ID новой транзакции.
  pub async fn begin_short(&mut self, parent: Option<TransactionShortId>) -> io::Result<TransactionShortId> {
    let parent: Option<TransactionFullId> = parent.map(|id: TransactionShortId| self.full(id));
    Ok(self.begin(parent).await?.short_id)
  }

  /// Читает состояние короткого ID из допустимой зоны.
  pub async fn state_short(&self, id: TransactionShortId) -> io::Result<TransactionState> {
    self.state(self.full(id)).await
  }

  /// Читает короткий ID родителя.
  pub async fn parent_short(&self, id: TransactionShortId) -> io::Result<Option<TransactionShortId>> {
    self.parent(self.full(id)).await
  }

  /// Сохраняет состояние короткого ID.
  pub async fn set_state_short(&mut self, id: TransactionShortId, state: TransactionState) -> io::Result<()> {
    self.set_state(self.full(id), state).await
  }

  fn full(&self, short_id: TransactionShortId) -> TransactionFullId {
    let epoch: u32 = if self.overlapping && short_id.is_high() {
      self.meta.epoch - 1
    } else {
      self.meta.epoch
    };
    TransactionFullId { epoch, short_id }
  }

  /// Выдаёт идентификатор новой активной транзакции и сохраняет её родителя, если он задан.
  /// Сохранённый интерфейс с полным ID. Для новых потребителей используется [`Self::begin_short`].
  pub async fn begin(&mut self, parent: Option<TransactionFullId>) -> io::Result<TransactionFullId> {
    self.ensure_ready()?;
    if let Some(parent) = parent {
      self.check_issued(parent)?;
    }
    let next: u32 = self
      .meta
      .last
      .map_or(0, TransactionShortId::get)
      .checked_add(1)
      .ok_or_else(|| io::Error::other("transaction ID epoch exhausted"))?;
    let short_id: TransactionShortId = TransactionShortId::new(next).expect("next transaction ID starts at 1");
    if self.overlapping && !short_id.is_low() {
      return Err(input("previous epoch must be retired before issuing middle-zone IDs"));
    }
    let parent_value: u32 = parent.map_or(0, |parent: TransactionFullId| parent.short_id.get());
    let (parent_key, parent_offset): (SegmentKey, usize) = self.address("parent", u64::from(next) * 4)?;
    let (state_key, state_offset): (SegmentKey, usize) = self.address("state", u64::from(next) / 4)?;

    self.interrupted = true;
    if self.meta.epoch != 0 && self.meta.last.is_none() {
      // Обе копии должны указывать на новую эпоху до перезаписи слотов предыдущей эпохи.
      self.publish(self.meta.epoch, None).await?;
    }
    self.ensure_segment(&parent_key, "parent").await?;
    let pin: Pin = self.pin(&parent_key).await?;
    pin
      .modify(|bytes: &mut [u8]| bytes[parent_offset..parent_offset + 4].copy_from_slice(bytemuck::bytes_of(&parent_value.to_le())))
      .await;
    pin.flush().await?;

    self.ensure_segment(&state_key, "state").await?;
    self
      .write_state(&state_key, state_offset, short_id, TransactionState::InProgress)
      .await?;
    let fs: Arc<dyn FileSystem> = self.cache.file_system().clone();
    let root: PathBuf = self.cache.database_root().to_path_buf();
    let lease: Arc<dyn StorageFile> = self.lease.clone();
    blocking::unblock(move || {
      let _lease: Arc<dyn StorageFile> = lease;
      fs.sync_directory(&root)
    })
    .await?;
    self.publish(self.meta.epoch, Some(short_id)).await?;
    self.interrupted = false;

    Ok(TransactionFullId {
      epoch: self.meta.epoch,
      short_id,
    })
  }

  /// Возвращает состояние ранее выданной транзакции текущей эпохи.
  pub async fn state(&self, id: TransactionFullId) -> io::Result<TransactionState> {
    self.check_issued(id)?;
    let (key, offset): (SegmentKey, usize) = self.address("state", u64::from(id.short_id.get()) / 4)?;
    let pin: Pin = self.pin(&key).await?;
    Ok(
      pin
        .read(|bytes: &[u8]| TransactionState_FLAGS::from_bits(bytes[offset]).state(id.short_id.get() % 4))
        .await,
    )
  }

  /// Возвращает короткий идентификатор родителя. Отсутствующей ссылке соответствует `None`.
  pub async fn parent(&self, id: TransactionFullId) -> io::Result<Option<TransactionShortId>> {
    self.check_issued(id)?;
    let (key, offset): (SegmentKey, usize) = self.address("parent", u64::from(id.short_id.get()) * 4)?;
    let pin: Pin = self.pin(&key).await?;
    let value: u32 = pin
      .read(|bytes: &[u8]| u32::from_le(bytemuck::pod_read_unaligned(&bytes[offset..offset + 4])))
      .await;
    if value == 0 {
      return Ok(None);
    }
    let parent: Option<TransactionShortId> = TransactionShortId::new(value)
      .filter(|&parent: &TransactionShortId| parent.compare(id.short_id, self.overlapping).is_ok_and(std::cmp::Ordering::is_lt));
    parent.map(Some).ok_or_else(|| invalid("invalid parent transaction ID"))
  }

  /// Синхронно подтверждает новое состояние на диске, сохраняя остальные состояния в байте.
  /// Условная фиксация допускается только для транзакции с родителем.
  pub async fn set_state(&mut self, id: TransactionFullId, target: TransactionState) -> io::Result<()> {
    let current: TransactionState = self.state(id).await?;
    if current == target {
      return Ok(());
    }
    let allowed: bool = match current {
      TransactionState::InProgress => match target {
        TransactionState::Committed | TransactionState::Aborted => true,
        TransactionState::SubCommitted => self.parent(id).await?.is_some(),
        TransactionState::InProgress => false,
      },
      TransactionState::SubCommitted => matches!(target, TransactionState::Committed | TransactionState::Aborted),
      TransactionState::Committed | TransactionState::Aborted => false,
    };
    if !allowed {
      return Err(input("invalid transaction state transition"));
    }
    let (key, offset): (SegmentKey, usize) = self.address("state", u64::from(id.short_id.get()) / 4)?;
    self.interrupted = true;
    self.write_state(&key, offset, id.short_id, target).await?;
    self.interrupted = false;
    Ok(())
  }

  /// Открывает следующую эпоху после исчерпания текущей.
  /// `confirm_reuse` подтверждает, что ни один потребитель больше не использует старые короткие ID.
  /// Вызывающая сторона удерживает барьер повторного использования до завершения операции.
  pub async fn advance_epoch(&mut self, confirm_reuse: impl FnOnce(u32) -> io::Result<bool>) -> io::Result<u32> {
    self.ensure_ready()?;
    if self.overlapping || self.meta.last.map(TransactionShortId::get) != Some(u32::MAX) {
      return Err(input("current transaction epoch is not exhausted"));
    }
    let epoch: u32 = self
      .meta
      .epoch
      .checked_add(1)
      .ok_or_else(|| io::Error::other("transaction epoch exhausted"))?;
    if !confirm_reuse(self.meta.epoch)? {
      return Err(io::Error::other("previous transaction IDs are still in use"));
    }
    self.interrupted = true;
    self.publish(epoch, None).await?;
    self.interrupted = false;
    Ok(epoch)
  }

  /// Начинает переходный режим. Подтверждение должно гарантировать отсутствие ссылок вне верхней зоны.
  pub async fn begin_overlap(&mut self, confirmed: bool) -> io::Result<()> {
    self.ensure_ready()?;
    if !confirmed || self.overlapping || self.next_short_id().is_some() {
      return Err(input("transaction rollover is blocked"));
    }
    let epoch: u32 = self
      .meta
      .epoch
      .checked_add(1)
      .ok_or_else(|| io::Error::other("transaction epoch exhausted"))?;
    self.interrupted = true;
    self.publish_cursor(epoch, None, true).await?;
    self.interrupted = false;
    Ok(())
  }

  /// Завершает переходный режим после очистки всех ссылок на предыдущую эпоху.
  pub async fn end_overlap(&mut self, confirmed: bool) -> io::Result<()> {
    self.ensure_ready()?;
    if !confirmed || !self.overlapping {
      return Err(input("previous epoch is still in use"));
    }
    self.interrupted = true;
    self.publish_cursor(self.meta.epoch, self.meta.last, false).await?;
    self.interrupted = false;
    Ok(())
  }

  fn ensure_ready(&self) -> io::Result<()> {
    if self.interrupted {
      return Err(io::Error::other("transaction store must be reopened after an interrupted update"));
    }
    Ok(())
  }

  fn check_issued(&self, id: TransactionFullId) -> io::Result<()> {
    self.ensure_ready()?;
    let previous: bool = self.overlapping && id.short_id.is_high() && id.epoch == self.meta.epoch - 1;
    let current: bool = id.epoch == self.meta.epoch
      && (!self.overlapping || id.short_id.is_low())
      && self.meta.last.is_some_and(|last: TransactionShortId| id.short_id <= last);
    if !(previous || current) {
      return Err(input("transaction ID is not issued in the current epoch"));
    }
    Ok(())
  }

  fn address(&self, set: &str, byte_index: u64) -> io::Result<(SegmentKey, usize)> {
    let size: u64 = self.meta.options.segment_size_bytes.into();
    let count: u64 = self.meta.options.segment_count_in_file.into();
    let segment: u64 = byte_index / size;
    let file: u64 = segment / count;
    let offset: u64 = (segment % count) * size;
    offset
      .checked_add(size)
      .ok_or_else(|| invalid("transaction segment offset overflow"))?;
    let prefix: &str = &self.cache.database().file_prefixes().transaction_prefix;
    Ok((
      SegmentKey {
        line: self.line,
        path: PathBuf::from(format!("{prefix}.{set}.{file}")),
        offset,
      },
      (byte_index % size) as usize,
    ))
  }

  async fn pin(&self, key: &SegmentKey) -> io::Result<Pin> {
    self
      .cache
      .get(key, self.meta.options.segment_size_bytes as usize, &self.lease)
      .await
  }

  async fn ensure_segment(&self, key: &SegmentKey, set: &str) -> io::Result<()> {
    let size: u64 = self.meta.options.segment_size_bytes.into();
    let mut required_length: u64 = 0;
    if let Some(last) = self.meta.last {
      let last: u64 = last.get().into();
      let byte_index: u64 = if set == "parent" { last * 4 } else { last / 4 };
      let (previous, _): (SegmentKey, usize) = self.address(set, byte_index)?;
      if previous.path == key.path {
        required_length = previous.offset + size;
      }
    }
    let path: PathBuf = self.cache.database_root().join(&key.path);
    let offset: u64 = key.offset;
    let end: u64 = offset + size;
    let fs: Arc<dyn FileSystem> = self.cache.file_system().clone();
    let lease: Arc<dyn StorageFile> = self.lease.clone();
    blocking::unblock(move || {
      let _lease: Arc<dyn StorageFile> = lease;
      let mode: FileMode = if required_length == 0 {
        FileMode::CreateIfMissing
      } else {
        FileMode::Write
      };
      let file: Box<dyn StorageFile> = fs.open(&path, mode)?;
      let length: u64 = file.size_bytes()?;
      if length < required_length {
        return Err(invalid("missing earlier transaction segments in file"));
      }
      if length < end {
        file.set_len(end)?;
        file.sync_all()?;
      }
      Ok(())
    })
    .await
  }

  async fn write_state(&self, key: &SegmentKey, offset: usize, id: TransactionShortId, state: TransactionState) -> io::Result<()> {
    let pin: Pin = self.pin(key).await?;
    pin
      .modify(|bytes: &mut [u8]| {
        let current: TransactionState_FLAGS = TransactionState_FLAGS::from_bits(bytes[offset]);
        bytes[offset] = current.with_state(id.get() % 4, state).into_bits();
      })
      .await;
    pin.flush().await
  }

  async fn publish(&mut self, epoch: u32, last: Option<TransactionShortId>) -> io::Result<()> {
    self.publish_cursor(epoch, last, self.overlapping).await
  }

  async fn publish_cursor(&mut self, epoch: u32, last: Option<TransactionShortId>, overlapping: bool) -> io::Result<()> {
    let generation: u64 = self
      .meta
      .generation
      .checked_add(1)
      .ok_or_else(|| io::Error::other("transaction metadata generation exhausted"))?;
    let cursor: TransactionCursor = TransactionCursor {
      epoch,
      last: last.map_or(0, TransactionShortId::get),
      overlapping,
      generation,
    };
    let file: Arc<dyn StorageFile> = self.cursor_file.clone();
    let lease: Arc<dyn StorageFile> = self.lease.clone();
    blocking::unblock(move || {
      let _lease: Arc<dyn StorageFile> = lease;
      cursor.store(file.as_ref())
    })
    .await?;
    self.meta.epoch = epoch;
    self.meta.last = last;
    self.meta.generation = generation;
    self.overlapping = overlapping;
    Ok(())
  }
}

impl Drop for TransactionStore {
  fn drop(&mut self) {
    self.cache.discard_line(self.line);
  }
}

fn input(message: &'static str) -> io::Error {
  io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn invalid(message: &'static str) -> io::Error {
  io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
#[path = "transaction_store_aatst.rs"]
mod tests;
