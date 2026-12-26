//! Сегментное хранилище транзакций.
//!
//! Управляет выдачей идентификаторов, состояниями и родителями через общее зеркало сегментов.

use std::{io, path::PathBuf, sync::Arc};

use db7_common::ByteOrder;
use db7_fs::{FileMode, FileSystem, StorageFile};
use db7_segment_cache_mirror::{Pin, SegmentCacheMirror, SegmentKey};

use crate::{
  TransactionFullId, TransactionOptions, TransactionShortId, TransactionState,
  transaction_meta::{self, TransactionMeta},
};

/// Монопольно открытое хранилище состояний и родительских ссылок.
pub struct TransactionStore {
  /// Общее зеркало и параметры БД.
  cache: Arc<SegmentCacheMirror>,

  /// Идентификатор данного открытия в зеркале.
  line: u64,

  /// Заблокированный файл метаданных, удерживающий владение сегментами в кеше.
  lease: Arc<dyn StorageFile>,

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
    let (lease, meta): (Box<dyn StorageFile>, TransactionMeta) = blocking::unblock(move || {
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
      let meta: TransactionMeta = if let Some(meta) = create {
        transaction_meta::store(lease.as_ref(), meta)?;
        fs.sync_directory(&root)?;
        meta
      } else {
        transaction_meta::load(lease.as_ref())?
      };
      Ok::<_, io::Error>((lease, meta))
    })
    .await?;
    meta.options.validate(cache.segment_memory_limit_bytes())?;
    let line: u64 = cache.register_line();
    Ok(Self {
      cache,
      line,
      lease: Arc::from(lease),
      meta,
      interrupted: false,
    })
  }

  /// Возвращает параметры раскладки сегментных файлов.
  pub fn options(&self) -> TransactionOptions {
    self.meta.options
  }

  /// Возвращает текущую эпоху выдачи идентификаторов.
  pub fn epoch(&self) -> u32 {
    self.meta.epoch
  }

  /// Выдаёт идентификатор новой активной транзакции и сохраняет её родителя, если он задан.
  /// Возвращает ошибку, если родитель не выдан в текущей эпохе или диапазон эпохи исчерпан.
  pub async fn begin(&mut self, parent: Option<TransactionFullId>) -> io::Result<TransactionFullId> {
    self.ensure_ready()?;
    if let Some(parent) = parent {
      self.check_issued(parent)?;
    }
    let next: u32 = self
      .meta
      .last
      .map_or(1, TransactionShortId::get)
      .checked_add(1)
      .ok_or_else(|| io::Error::other("transaction ID epoch exhausted"))?;
    let short_id: TransactionShortId = TransactionShortId::new(next).expect("next transaction ID starts at 2");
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
      .modify(|bytes: &mut [u8]| ByteOrder::LittleEndian.put(&mut bytes[parent_offset..parent_offset + 4], parent_value.into()))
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
    let shift: u32 = bit_offset(id.short_id);
    let pin: Pin = self.pin(&key).await?;
    Ok(pin.read(|bytes: &[u8]| TransactionState::from_bits(bytes[offset] >> shift)).await)
  }

  /// Возвращает короткий идентификатор родителя. Отсутствующей ссылке соответствует `None`.
  pub async fn parent(&self, id: TransactionFullId) -> io::Result<Option<TransactionShortId>> {
    self.check_issued(id)?;
    let (key, offset): (SegmentKey, usize) = self.address("parent", u64::from(id.short_id.get()) * 4)?;
    let pin: Pin = self.pin(&key).await?;
    let value: u32 = pin
      .read(|bytes: &[u8]| ByteOrder::LittleEndian.read(&bytes[offset..offset + 4]) as u32)
      .await;
    if value == 0 {
      return Ok(None);
    }
    let parent: Option<TransactionShortId> = TransactionShortId::new(value).filter(|&parent: &TransactionShortId| parent < id.short_id);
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
    if self.meta.last.map(TransactionShortId::get) != Some(u32::MAX) {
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

  fn ensure_ready(&self) -> io::Result<()> {
    if self.interrupted {
      return Err(io::Error::other("transaction store must be reopened after an interrupted update"));
    }
    Ok(())
  }

  fn check_issued(&self, id: TransactionFullId) -> io::Result<()> {
    self.ensure_ready()?;
    if id.epoch != self.meta.epoch || self.meta.last.is_none_or(|last: TransactionShortId| id.short_id > last) {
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
    let shift: u32 = bit_offset(id);
    let mask: u8 = 0b11 << shift;
    let pin: Pin = self.pin(key).await?;
    pin
      .modify(|bytes: &mut [u8]| bytes[offset] = (bytes[offset] & !mask) | ((state as u8) << shift))
      .await;
    pin.flush().await
  }

  async fn publish(&mut self, epoch: u32, last: Option<TransactionShortId>) -> io::Result<()> {
    let generation: u64 = self
      .meta
      .generation
      .checked_add(1)
      .ok_or_else(|| io::Error::other("transaction metadata generation exhausted"))?;
    let meta: TransactionMeta = TransactionMeta {
      epoch,
      last,
      generation,
      ..self.meta
    };
    let lease: Arc<dyn StorageFile> = self.lease.clone();
    blocking::unblock(move || transaction_meta::store(lease.as_ref(), meta)).await?;
    self.meta = meta;
    Ok(())
  }
}

impl Drop for TransactionStore {
  fn drop(&mut self) {
    self.cache.discard_line(self.line);
  }
}

fn bit_offset(id: TransactionShortId) -> u32 {
  2 * (id.get() % 4)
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
