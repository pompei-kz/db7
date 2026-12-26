//! Проверки сегментного хранилища транзакций.
//!
//! Используют файловую систему в памяти и моделируют сбои при выдаче идентификаторов.

use std::{
  path::Path,
  sync::atomic::{AtomicU8, Ordering},
};

use db7_database::{Database, DatabaseFilePrefixes};
use db7_fs::MemoryFileSystem;

use super::*;

fn test_options() -> TransactionOptions {
  TransactionOptions {
    segment_size_bytes: 4,
    segment_count_in_file: 1,
  }
}

/// Проверяет раскладку состояний и родителей через границы байтов и файлов при бюджете в один сегмент.
#[tokio::test]
async fn packs_states_and_parents_and_reopens_without_reusing_ids() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let prefixes: DatabaseFilePrefixes = DatabaseFilePrefixes {
    transaction_prefix: "сделки".into(),
    wal_prefix: "WL".into(),
  };
  Database::create(fs.directory(), prefixes, fs.as_ref())?;
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_file_system(fs.directory(), 4, fs.clone())?);
  let mut store: TransactionStore = TransactionStore::create(cache.clone(), test_options()).await?;
  let unissued: TransactionFullId = TransactionFullId {
    epoch: 0,
    short_id: TransactionShortId::new(2).unwrap(),
  };

  //
  //
  let active_before_issue: io::Result<TransactionState> = store.state(unissued).await;
  let invalid_parent: io::Result<TransactionFullId> = store.begin(Some(unissued)).await;
  let parent: TransactionFullId = store.begin(None).await?;
  let child: TransactionFullId = store.begin(Some(parent)).await?;
  let aborted: TransactionFullId = store.begin(None).await?;
  let mut last: TransactionFullId = aborted;
  for _ in 5..=16 {
    last = store.begin(None).await?;
  }

  store.set_state(parent, TransactionState::Committed).await?;
  store.set_state(child, TransactionState::SubCommitted).await?;
  store.set_state(aborted, TransactionState::Aborted).await?;
  let no_parent: io::Result<()> = store.set_state(last, TransactionState::SubCommitted).await;
  store.set_state(last, TransactionState::Committed).await?;
  let forbidden: io::Result<()> = store.set_state(parent, TransactionState::Aborted).await;
  let duplicate: io::Result<TransactionStore> = TransactionStore::open(cache.clone()).await;
  drop(store);

  let mut reopened: TransactionStore = TransactionStore::open(cache).await?;
  let next: TransactionFullId = reopened.begin(None).await?;
  //
  //

  assert!(active_before_issue.is_err());
  assert!(invalid_parent.is_err());
  assert!(forbidden.is_err());
  assert!(no_parent.is_err());
  assert!(duplicate.is_err());
  assert_eq!(parent, unissued);
  assert_eq!(next.short_id.get(), 17);

  assert_eq!(reopened.state(parent).await?, TransactionState::Committed);
  assert_eq!(reopened.state(child).await?, TransactionState::SubCommitted);
  assert_eq!(reopened.state(aborted).await?, TransactionState::Aborted);
  assert_eq!(reopened.state(last).await?, TransactionState::Committed);
  assert_eq!(reopened.state(next).await?, TransactionState::InProgress);
  assert_eq!(reopened.parent(parent).await?, None);
  assert_eq!(reopened.parent(child).await?, Some(parent.short_id));

  assert_eq!(fs.read(fs.directory().join("сделки.state.0"))?, [0b1101_0000, 2, 0, 0]);
  assert_eq!(fs.read(fs.directory().join("сделки.state.1"))?, [1, 0, 0, 0]);
  assert_eq!(fs.read(fs.directory().join("сделки.parent.3"))?, 2u32.to_le_bytes());
  assert!(TransactionShortId::new(0).is_none());
  assert!(TransactionShortId::new(1).is_none());
  Ok(())
}

/// Проверяет адресацию последнего короткого ID и повторную выдачу после подтверждённого перехода эпохи.
#[tokio::test]
async fn requires_reuse_barrier_and_preserves_epoch_after_reopen() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_file_system(fs.directory(), 4, fs.clone())?);
  let mut store: TransactionStore = TransactionStore::create(cache.clone(), test_options()).await?;
  let old: TransactionFullId = store.begin(None).await?;
  store.set_state(old, TransactionState::Committed).await?;
  fs.write(fs.directory().join("tr.state.268435455"), [0; 4])?;
  store.publish(0, TransactionShortId::new(u32::MAX - 1)).await?;

  //
  //
  let max_id: TransactionFullId = store.begin(None).await?;
  let exhausted: io::Result<TransactionFullId> = store.begin(None).await;
  let blocked: io::Result<u32> = store.advance_epoch(|_: u32| Ok(false)).await;
  let epoch: u32 = store.advance_epoch(|epoch: u32| Ok(epoch == 0)).await?;
  drop(store);

  let mut reopened: TransactionStore = TransactionStore::open(cache.clone()).await?;
  let reused: TransactionFullId = reopened.begin(None).await?;
  let outdated: io::Result<TransactionState> = reopened.state(old).await;
  let current: TransactionState = reopened.state(reused).await?;
  reopened.publish(u32::MAX, TransactionShortId::new(u32::MAX)).await?;
  let overflow: io::Result<u32> = reopened.advance_epoch(|_: u32| Ok(true)).await;
  //
  //

  assert_eq!(max_id.short_id.get(), u32::MAX);
  assert!(exhausted.is_err());
  assert!(blocked.is_err());
  assert!(overflow.is_err());

  assert_eq!(epoch, 1);
  assert_eq!(
    reused,
    TransactionFullId {
      epoch,
      short_id: old.short_id
    }
  );
  assert!(outdated.is_err());
  assert_eq!(current, TransactionState::InProgress);
  assert_eq!(fs.read(fs.directory().join("tr.parent.4294967295"))?, [0; 4]);
  assert_eq!(fs.read(fs.directory().join("tr.state.268435455"))?, [0; 4]);
  Ok(())
}

/// Файловая система с одноразовым отказом выделения файла или синхронизации перед публикацией.
#[derive(Default)]
struct FailingFileSystem {
  /// Файлы тестовой БД.
  inner: MemoryFileSystem,

  /// Точка отказа. Код 1 относится к файлу родителя, код 2 — к синхронизации каталога.
  fault: AtomicU8,
}

impl FileSystem for FailingFileSystem {
  fn canonicalize_directory(&self, path: &Path) -> io::Result<PathBuf> {
    self.inner.canonicalize_directory(path)
  }

  fn read_dir_names(&self, directory: &Path) -> io::Result<Vec<std::ffi::OsString>> {
    self.inner.read_dir_names(directory)
  }

  fn open(&self, path: &Path, mode: FileMode) -> io::Result<Box<dyn StorageFile>> {
    if matches!(mode, FileMode::Write)
      && path.ends_with("tr.parent.3")
      && self.fault.compare_exchange(1, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    {
      return Err(io::Error::other("simulated transaction parent write failure"));
    }
    self.inner.open(path, mode)
  }

  fn sync_directory(&self, directory: &Path) -> io::Result<()> {
    if self.fault.compare_exchange(2, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
      return Err(io::Error::other("simulated failure before publishing the transaction ID"));
    }
    self.inner.sync_directory(directory)
  }
}

/// Проверяет, что сбой записи сегмента или сбой перед публикацией оставляет неподтверждённый ID доступным для повторной выдачи.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn begin__restores_last_confirmed_boundary_after_io_failure() -> io::Result<()> {
  for fault in [1, 2] {
    let fs: Arc<FailingFileSystem> = Arc::default();
    let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_file_system(fs.inner.directory(), 4, fs.clone())?);
    let mut store: TransactionStore = TransactionStore::create(cache.clone(), test_options()).await?;
    let confirmed: TransactionFullId = store.begin(None).await?;
    store.set_state(confirmed, TransactionState::Committed).await?;
    let pending: TransactionFullId = TransactionFullId {
      epoch: 0,
      short_id: TransactionShortId::new(3).unwrap(),
    };
    fs.fault.store(fault, Ordering::SeqCst);

    //
    //
    let failure: io::Result<TransactionFullId> = store.begin(Some(confirmed)).await;
    let interrupted: io::Result<TransactionFullId> = store.begin(None).await;
    drop(store);
    let mut reopened: TransactionStore = TransactionStore::open(cache).await?;
    let unseen: io::Result<TransactionState> = reopened.state(pending).await;
    let reissued: TransactionFullId = reopened.begin(None).await?;
    //
    //

    assert!(failure.is_err());
    assert!(interrupted.is_err());
    assert!(unseen.is_err());

    assert_eq!(reissued, pending);
    assert_eq!(reopened.parent(reissued).await?, None);
    assert_eq!(reopened.state(reissued).await?, TransactionState::InProgress);
    assert_eq!(reopened.state(confirmed).await?, TransactionState::Committed);
  }
  Ok(())
}
