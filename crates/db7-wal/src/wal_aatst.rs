//! Проверки предварительного журнала в файловой системе ОЗУ.
//!
//! Покрывают границы файлов, повтор, контрольный сброс и восстановление подтверждённой длины.

use db7_fs::MemoryFileSystem;

use super::*;
use db7_common::ByteOrder;

fn options(order: ByteOrder) -> WalOptions {
  WalOptions {
    byte_order: order,
    segment_size_bytes: 16,
    segment_count_on_file: 1,
  }
}

/// Проверяет разделение заголовка между файлами при бюджете кеша в один сегмент и чтение после переоткрытия.
#[tokio::test]
async fn crosses_file_boundaries_and_preserves_record_order() -> io::Result<()> {
  for order in [ByteOrder::LittleEndian, ByteOrder::BigEndian] {
    let fs: Arc<MemoryFileSystem> = Arc::default();
    let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_file_system(fs.directory(), 16, fs.clone())?);
    let mut wal: Wal = Wal::create_default(fs.directory(), options(order), cache.clone()).await?;

    let first: WalRecord = WalRecord::DemoBytes(vec![7; 8]);
    let second: WalRecord = WalRecord::DemoBytes(vec![8; 4]);
    let third: WalRecord = WalRecord::DemoBytes(Vec::new());

    //
    //
    let start: WalRecordRef = wal.append(&first).await?;
    let crossing: WalRecordRef = wal.append(&second).await?;
    let third_ref: WalRecordRef = wal.append(&third).await?;
    let end: WalRecordRef = wal.sync().await?;
    drop(wal);

    let reopened: Wal = Wal::open_default(fs.directory(), cache).await?;
    let mut replayed: Vec<(WalRecordRef, WalRecord)> = Vec::new();
    reopened
      .replay(|position: WalRecordRef, record: WalRecord| {
        replayed.push((position, record));
        Ok(())
      })
      .await?;
    //
    //

    assert_eq!(start, WalRecordRef::default());
    assert_eq!(
      crossing,
      WalRecordRef {
        segment_index: 0,
        offset_in_segment: 14
      }
    );
    assert_eq!(
      third_ref,
      WalRecordRef {
        segment_index: 1,
        offset_in_segment: 8
      }
    );
    assert_eq!(
      end,
      WalRecordRef {
        segment_index: 1,
        offset_in_segment: 14
      }
    );
    assert_eq!(replayed, [(start, first), (crossing, second), (third_ref, third)]);

    let file0: Vec<u8> = fs.read(fs.directory().join("WL.0"))?;
    let file1: Vec<u8> = fs.read(fs.directory().join("WL.1"))?;
    let header: [u8; 6] = match order {
      ByteOrder::LittleEndian => [10, 0, 0, 0, 1, 0],
      ByteOrder::BigEndian => [0, 0, 0, 10, 0, 1],
    };
    assert_eq!(&file0[14..], &header[..2]);
    assert_eq!(&file1[..4], &header[2..]);
  }
  Ok(())
}

/// Проверяет игнорирование записанного, но не подтверждённого хвоста и его переиспользование после открытия.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn open__ignores_unconfirmed_tail_and_reuses_its_address() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_file_system(fs.directory(), 16, fs.clone())?);
  let mut wal: Wal = Wal::create(fs.directory(), "journal", options(ByteOrder::LittleEndian), cache.clone()).await?;
  let first: WalRecord = WalRecord::DemoBytes(vec![0; 10]);
  let unconfirmed: WalRecord = WalRecord::DemoBytes(vec![1; 8]);
  let replacement: WalRecord = WalRecord::DemoBytes(vec![2; 3]);
  wal.append(&first).await?;
  let original_end: WalRecordRef = wal.sync().await?;

  //
  //
  wal.append(&unconfirmed).await?;
  cache.flush_line(wal.line).await?;
  drop(wal);

  let mut reopened: Wal = Wal::open(fs.directory(), "journal", cache).await?;
  let old_tail: Option<(WalRecord, WalRecordRef)> = reopened.read_next(original_end).await?;
  let replacement_ref: WalRecordRef = reopened.append(&replacement).await?;
  let end: WalRecordRef = reopened.sync().await?;
  let read: Option<(WalRecord, WalRecordRef)> = reopened.read_next(replacement_ref).await?;
  //
  //

  assert_eq!(
    original_end,
    WalRecordRef {
      segment_index: 1,
      offset_in_segment: 0
    }
  );
  assert_eq!(old_tail, None);
  assert_eq!(replacement_ref, original_end);
  assert_eq!(read, Some((replacement, end)));

  assert!(
    fs.read_dir_names(fs.directory())?
      .contains(&std::ffi::OsString::from("journal.meta"))
  );
  Ok(())
}

/// Проверяет, что ошибка сброса метаданных БД сохраняет Redo, а успешный сброс продвигает его к следующей записи.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn checkpoint__publishes_redo_only_after_successful_flush() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_file_system(fs.directory(), 32, fs.clone())?);
  let mut wal: Wal = Wal::create(fs.directory(), "WL", options(ByteOrder::BigEndian), cache.clone()).await?;
  let record: WalRecord = WalRecord::DemoBytes(vec![42; 2]);
  wal.append(&record).await?;

  //
  //
  let failed: io::Result<WalRecordRef> = wal.checkpoint(async || Err(io::Error::other("metadata flush failed"))).await;
  let redo_after_failure: WalRecordRef = wal.metadata().redo;
  let end: WalRecordRef = wal.checkpoint(async || Ok(())).await?;
  drop(wal);

  let mut reopened: Wal = Wal::open(fs.directory(), "WL", cache).await?;
  let mut replayed: Vec<WalRecord> = Vec::new();
  reopened
    .replay(|_: WalRecordRef, record: WalRecord| {
      replayed.push(record);
      Ok(())
    })
    .await?;
  let next: WalRecordRef = reopened.append(&record).await?;
  //
  //

  assert!(failed.is_err());
  assert_eq!(redo_after_failure, WalRecordRef::default());

  assert_eq!(reopened.metadata().redo, end);
  assert!(replayed.is_empty());
  assert_eq!(next, end);
  Ok(())
}

/// Проверяет отказ при повреждении длины записи внутри подтверждённой области.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn read_next__rejects_truncated_confirmed_record() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_file_system(fs.directory(), 16, fs.clone())?);
  let mut wal: Wal = Wal::create(fs.directory(), "WL", options(ByteOrder::LittleEndian), cache.clone()).await?;
  let start: WalRecordRef = wal.append(&WalRecord::DemoBytes(vec![1])).await?;
  wal.sync().await?;
  drop(wal);

  let path: PathBuf = fs.directory().join("WL.0");
  let file: Box<dyn StorageFile> = fs.open(&path, FileMode::Write)?;
  file.write_all_at(0, &16u32.to_le_bytes())?;
  let reopened: Wal = Wal::open(fs.directory(), "WL", cache).await?;

  //
  //
  let error: io::Error = reopened.read_next(start).await.unwrap_err();
  //
  //

  assert_eq!(error.kind(), io::ErrorKind::InvalidData);
  Ok(())
}

/// Файловая система для отказа при синхронизации каталога между записью сегментов и публикацией метаданных WAL.
#[derive(Default)]
struct FailingDirectorySync {
  /// Файлы тестовой БД.
  inner: MemoryFileSystem,

  /// Разрешает один запланированный отказ.
  fail_next: std::sync::atomic::AtomicBool,
}

impl FileSystem for FailingDirectorySync {
  fn canonicalize_directory(&self, path: &Path) -> io::Result<PathBuf> {
    self.inner.canonicalize_directory(path)
  }

  fn read_dir_names(&self, directory: &Path) -> io::Result<Vec<std::ffi::OsString>> {
    self.inner.read_dir_names(directory)
  }

  fn open(&self, path: &Path, mode: FileMode) -> io::Result<Box<dyn StorageFile>> {
    self.inner.open(path, mode)
  }

  fn sync_directory(&self, directory: &Path) -> io::Result<()> {
    if self.fail_next.swap(false, std::sync::atomic::Ordering::SeqCst) {
      return Err(io::Error::other("simulated directory sync failure"));
    }
    self.inner.sync_directory(directory)
  }
}

/// Проверяет, что сбой между синхронизацией сегментов и публикацией конца сохраняет предыдущую границу.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn sync__keeps_old_end_when_publication_is_interrupted() -> io::Result<()> {
  let fs: Arc<FailingDirectorySync> = Arc::default();
  let directory: &Path = fs.inner.directory();
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_file_system(directory, 16, fs.clone())?);
  let mut wal: Wal = Wal::create(directory, "WL", options(ByteOrder::LittleEndian), cache.clone()).await?;
  let record: WalRecord = WalRecord::DemoBytes(vec![7]);
  let start: WalRecordRef = wal.append(&record).await?;
  fs.fail_next.store(true, std::sync::atomic::Ordering::SeqCst);

  //
  //
  let failed: io::Result<WalRecordRef> = wal.sync().await;
  let retry: io::Result<WalRecordRef> = wal.append(&record).await;
  drop(wal);
  let reopened: Wal = Wal::open(directory, "WL", cache).await?;
  let tail: Option<(WalRecord, WalRecordRef)> = reopened.read_next(start).await?;
  //
  //

  assert!(failed.is_err());
  assert!(retry.is_err());

  assert_eq!(reopened.metadata().durable_end, start);
  assert_eq!(tail, None);
  assert_eq!(&fs.inner.read(directory.join("WL.0"))?[..7], &[7, 0, 0, 0, 1, 0, 7]);
  Ok(())
}

/// Проверяет сброс изменённого слота другой линии перед публикацией Redo WALRR.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn checkpoint__flushes_non_wal_slots_before_advancing_redo() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_file_system(fs.directory(), 32, fs.clone())?);
  let mut wal: Wal = Wal::create(fs.directory(), "WL", options(ByteOrder::LittleEndian), cache.clone()).await?;
  wal.append(&WalRecord::DemoBytes(vec![42])).await?;
  let confirmed: WalRecordRef = wal.sync().await?;

  let path: PathBuf = fs.directory().join("data.0");
  let key: SegmentKey = SegmentKey {
    line: cache.register_line(),
    path: PathBuf::from("data.0"),
    offset: 0,
  };
  fs.write(&path, [0; 16])?;
  let owner: Arc<dyn StorageFile> = Arc::from(fs.open(&path, FileMode::Read)?);
  let pin: Pin = cache.get(&key, 16, &owner).await?;
  pin.modify(|bytes: &mut [u8]| bytes[0] = 42).await;
  drop(pin);
  let moved: PathBuf = fs.directory().join("data.moved");
  fs.rename(&path, &moved)?;

  //
  //
  let failed: io::Result<WalRecordRef> = wal.checkpoint(async || Ok(())).await;
  let redo_after_error: WalRecordRef = wal.metadata().redo;
  fs.rename(moved, &path)?;
  let redo: WalRecordRef = wal
    .checkpoint(async || {
      if fs.read(&path)?[0] != 42 {
        return Err(io::Error::other("data segment is still dirty"));
      }
      Ok(())
    })
    .await?;
  //
  //

  assert!(failed.is_err());
  assert_eq!(redo_after_error, WalRecordRef::default());

  assert_eq!(redo, confirmed);
  assert_eq!(wal.metadata().redo, confirmed);
  Ok(())
}

/// Проверяет создание и переоткрытие WAL с префиксом UTF-8 из метаданных БД.
#[tokio::test]
async fn uses_database_prefix_for_wal_files() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let prefixes: db7_database::DatabaseFilePrefixes = db7_database::DatabaseFilePrefixes {
    transaction_prefix: "tr".into(),
    wal_prefix: "журнал".into(),
  };
  db7_database::Database::create(fs.directory(), prefixes, fs.as_ref())?;

  //
  //
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_file_system(fs.directory(), 16, fs.clone())?);
  let mut wal: Wal = Wal::create_for_database(options(ByteOrder::LittleEndian), cache).await?;
  let start: WalRecordRef = wal.append(&WalRecord::DemoBytes(vec![1])).await?;
  wal.sync().await?;
  drop(wal);

  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_file_system(fs.directory(), 16, fs.clone())?);
  let reopened: Wal = Wal::open_for_database(cache).await?;
  let record: Option<(WalRecord, WalRecordRef)> = reopened.read_next(start).await?;
  //
  //

  assert_eq!(
    record.map(|(record, _): (WalRecord, WalRecordRef)| record),
    Some(WalRecord::DemoBytes(vec![1]))
  );
  assert!(fs.read(fs.directory().join("журнал.meta")).is_ok());
  assert!(fs.read(fs.directory().join("журнал.0")).is_ok());
  Ok(())
}
