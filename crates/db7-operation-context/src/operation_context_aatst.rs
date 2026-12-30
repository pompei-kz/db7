//! Сквозные проверки операционной в файловой системе ОЗУ.
//!
//! Проверяют отложенную выдачу ID, видимость версий и повторное открытие после штатного сброса.

use std::{io, sync::Arc};

use db7_common::ByteOrder;
use db7_fs::{FileMode, FileSystem, MemoryFileSystem, StorageFile};
use db7_segment_cache_mirror::SegmentCacheMirror;
use db7_storage::{ColumnType, ColumnValue, DataLineId, LineOptions, PhysicalTable, SegmentIndex, TableSchema, TupleHeader_DATA};
use db7_tr::{TransactionOptions, TransactionShortId, TransactionState, TransactionStore};
use db7_wal::{Wal, WalOptions};

use crate::{OperationContextHandle, OperationContextManager, OperationDatabase, SnapshotId, TupleRef};

#[path = "operation_context_for_tests.rs"]
mod support;

use support::{int_pair, two_int_columns};

/// Проверяет снимок, замену строки новой версией, долговечность фиксации и видимость при переоткрытии.
#[tokio::test]
async fn updates_version_and_reopens_after_commit() -> io::Result<()> {
  //
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let root: &std::path::Path = fs.directory();
  let data_line_id: DataLineId = DataLineId::new(75);
  let original_tuple: TupleRef = TupleRef { segment_index: SegmentIndex(0), tuple_index: 0 };

  let second_tuple: TupleRef = TupleRef { tuple_index: 1, ..original_tuple };

  // Подготовка 1. Создаём WAL, структуру таблицы и две исходные строки в файловой системе ОЗУ.
  {
    let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(root, fs.as_ref())?);
    let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));
    let _wal: Wal = Wal::create_for_database(WalOptions { segment_size_bytes: 1024, ..WalOptions::default() }, cache.clone()).await?;

    let mut transactions: TransactionStore = TransactionStore::create(
      cache.clone(),
      TransactionOptions { segment_size_bytes: 1024, ..TransactionOptions::default() },
    )
    .await?;
    let mut table: PhysicalTable = PhysicalTable::create(
      root,
      data_line_id,
      LineOptions { segment_size_bytes: 1024, ..LineOptions::default() },
      cache,
    )
    .await?;

    fs.write(table.structure_path(), two_int_columns().encode()?)?;

    let creator: TransactionShortId = transactions.begin_short(None).await?;
    table.append(creator, &int_pair(10, -20)?).await?;
    table.append(creator, &int_pair(30, 40)?).await?;
    table.flush().await?;
    transactions.set_state_short(creator, TransactionState::Committed).await?;
  }

  // Подготовка 2. Открываем подготовленные файлы через новое зеркало и создаём операционную.
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(root, fs.as_ref())?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));
  let mut wal: Wal = Wal::open_for_database(cache.clone()).await?;
  let transactions: TransactionStore = TransactionStore::open(cache.clone()).await?;
  let table: PhysicalTable = PhysicalTable::open(root, data_line_id, cache).await?;
  let columns: Vec<ColumnType> = TableSchema::decode_columns(&fs.read(table.structure_path())?)?;
  let schema: TableSchema<'_> = TableSchema::new(&columns);
  let order: ByteOrder = table.line().metadata().data_byte_order;
  let db: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(transactions));
  db.register_table(table).await?;

  let manager: OperationContextManager = OperationContextManager::default();
  let mut operation: OperationContextHandle<'_> = manager.create(db.clone());

  //
  //
  operation.begin_transaction()?;
  let snapshot: SnapshotId = operation.create_snapshot().await?;
  let original_body: Vec<u8> = operation
    .read_row(snapshot, DataLineId::new(75), original_tuple)
    .await?
    .expect("original row is visible");
  let second_body: Vec<u8> = operation
    .read_row(snapshot, DataLineId::new(75), second_tuple)
    .await?
    .expect("second row is visible");
  let lazy: Option<TransactionShortId> = operation.transaction_id();

  let replacement: TupleRef = operation
    .update_row(snapshot, DataLineId::new(75), original_tuple, &int_pair(10, -21)?)
    .await?;
  let tx: TransactionShortId = operation.transaction_id().expect("update allocates an ID");
  operation.close_snapshot(snapshot).await?;
  operation.commit_transaction().await?;
  wal.checkpoint(async || Ok(())).await?;
  drop(wal);
  operation.close().await?;
  drop(db);

  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(root, fs.as_ref())?);

  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));
  let table: PhysicalTable = PhysicalTable::open(root, data_line_id, cache.clone()).await?;
  let (old_header, old_body): (TupleHeader_DATA, Vec<u8>) = table.read(original_tuple).await?;
  let (new_header, new_body): (TupleHeader_DATA, Vec<u8>) = table.read(replacement).await?;
  let transactions: TransactionStore = TransactionStore::open(cache.clone()).await?;
  let committed: TransactionState = transactions.state_short(tx).await?;
  let reopened: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(transactions));
  reopened.register_table(table).await?;
  let mut operation: OperationContextHandle<'_> = manager.create(reopened);
  operation.begin_transaction()?;
  let snapshot: SnapshotId = operation.create_snapshot().await?;
  let invisible: Option<Vec<u8>> = operation.read_row(snapshot, DataLineId::new(75), original_tuple).await?;
  let visible: Option<Vec<u8>> = operation.read_row(snapshot, DataLineId::new(75), replacement).await?;
  let unchanged: Option<Vec<u8>> = operation.read_row(snapshot, DataLineId::new(75), second_tuple).await?;
  operation.close().await?;
  //
  //

  assert_eq!(columns, [ColumnType::Int32; 2]);
  assert_eq!(
    schema.decode_tuple_body(order, &original_body)?,
    [ColumnValue::Int32(10), ColumnValue::Int32(-20)]
  );
  assert_eq!(
    schema.decode_tuple_body(order, &second_body)?,
    [ColumnValue::Int32(30), ColumnValue::Int32(40)]
  );
  assert_eq!(lazy, None);
  assert_ne!(original_tuple, replacement);
  assert_eq!(committed, TransactionState::Committed);

  assert_eq!(
    schema.decode_tuple_body(order, &old_body)?,
    [ColumnValue::Int32(10), ColumnValue::Int32(-20)]
  );
  let invalidated_by: Option<TransactionShortId> = old_header.invalidated_by_transaction_id;
  assert_eq!(invalidated_by, Some(tx));
  assert_eq!(
    schema.decode_tuple_body(order, &new_body)?,
    [ColumnValue::Int32(10), ColumnValue::Int32(-21)]
  );
  let created_by: TransactionShortId = new_header.created_by_transaction_id;
  assert_eq!(created_by, tx);
  assert_eq!(invisible, None);
  assert_eq!(
    schema.decode_tuple_body(order, &visible.expect("replacement is visible"))?,
    [ColumnValue::Int32(10), ColumnValue::Int32(-21)]
  );
  assert_eq!(
    schema.decode_tuple_body(order, &unchanged.expect("second row is still visible"))?,
    [ColumnValue::Int32(30), ColumnValue::Int32(40)]
  );
  Ok(())
}

/// Проверяет контекст операционной и имя отсутствующей точки сохранения в ошибках.
#[tokio::test]
async fn reports_operation_context_and_missing_savepoint_parameters() -> io::Result<()> {
  //
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref())?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));
  let transactions: TransactionStore = TransactionStore::create(
    cache,
    TransactionOptions { segment_size_bytes: 1024, ..TransactionOptions::default() },
  )
  .await?;
  let db: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(transactions));
  let manager: OperationContextManager = OperationContextManager::default();
  let mut operation: OperationContextHandle<'_> = manager.create(db);
  let context_id: u64 = operation.id();
  operation.begin_transaction()?;

  //
  //
  let duplicate: io::Error = operation.begin_transaction().unwrap_err();
  let missing: io::Error = operation.rollback_to_savepoint("missing").await.unwrap_err();
  //
  //

  let duplicate: &db7_err::DbError = db7_err::find_db_error(&duplicate).unwrap();
  assert_eq!(duplicate.code(), db7_err::ErrorCode::OperationContextClosedOrAlreadyHasTransaction);
  assert!(
    duplicate
      .parameters()
      .contains(&db7_err::ErrorParameter::Unsigned { name: "context_id", value: context_id })
  );
  assert!(
    duplicate
      .parameters()
      .contains(&db7_err::ErrorParameter::Unsigned { name: "scope_count", value: 1 })
  );
  let missing: &db7_err::DbError = db7_err::find_db_error(&missing).unwrap();
  assert_eq!(missing.code(), db7_err::ErrorCode::UnknownSavepoint);
  assert!(
    missing
      .parameters()
      .contains(&db7_err::ErrorParameter::Text { name: "savepoint", value: "missing".into() })
  );
  Ok(())
}

/// Проверяет остановку выдачи при неизвестном составе таблиц, очистку ссылок и отмену старых снимков до смены эпохи.
#[tokio::test]
async fn freezes_old_creators_and_revokes_blocking_snapshots() -> io::Result<()> {
  //
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let root: &std::path::Path = fs.directory();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(root, fs.as_ref())?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));
  let mut transactions: TransactionStore = TransactionStore::create(
    cache.clone(),
    TransactionOptions { segment_size_bytes: 1024, ..TransactionOptions::default() },
  )
  .await?;
  let aborted: TransactionShortId = transactions.begin_short(None).await?;
  transactions.set_state_short(aborted, TransactionState::Aborted).await?;
  let creator: TransactionShortId = transactions.begin_short(None).await?;
  transactions.set_state_short(creator, TransactionState::Committed).await?;
  drop(transactions);

  let cursor: Box<dyn StorageFile> = fs.open(&root.join("db.meta"), FileMode::ReadWrite)?;
  let previous: db7_database::TransactionCursor = db7_database::TransactionCursor::load(cursor.as_ref())?.unwrap();
  db7_database::TransactionCursor { last: u32::MAX, generation: previous.generation + 1, ..previous }.store(cursor.as_ref())?;
  let transactions: TransactionStore = TransactionStore::open(cache.clone()).await?;
  let db: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(transactions));
  let mut table: PhysicalTable = PhysicalTable::create(
    root,
    DataLineId::new(75),
    LineOptions { segment_size_bytes: 1024, ..LineOptions::default() },
    cache,
  )
  .await?;
  let obsolete: TupleRef = table.append(aborted, b"aborted").await?;
  let address: TupleRef = table.append(creator, b"stable").await?;
  db.register_table(table).await?;

  let manager: OperationContextManager = OperationContextManager::default();
  let mut operation: OperationContextHandle<'_> = manager.create(db.clone());
  operation.begin_transaction()?;
  let snapshot: SnapshotId = operation.create_snapshot().await?;
  let mut old_operation: OperationContextHandle<'_> = manager.create(db.clone());
  old_operation.begin_transaction()?;
  let old_snapshot: SnapshotId = old_operation.create_snapshot().await?;
  db.state
    .lock()
    .await
    .snapshots
    .get_mut(&old_snapshot)
    .unwrap()
    .last_issued_transaction_id = Some(creator);

  //
  //
  let hidden_before_cleanup: Option<Vec<u8>> = operation.read_row(snapshot, DataLineId::new(75), obsolete).await?;
  let declined: io::Result<()> = db.maintain_transaction_ids(|_: &[DataLineId]| Ok(false)).await;
  db.maintain_transaction_ids(|ids: &[DataLineId]| Ok(ids == [DataLineId::new(75)]))
    .await?;
  let visible: Option<Vec<u8>> = operation.read_row(snapshot, DataLineId::new(75), address).await?;
  let revoked: io::Result<Option<Vec<u8>>> = old_operation.read_row(old_snapshot, DataLineId::new(75), address).await;
  let revoked_transaction: io::Result<SnapshotId> = old_operation.create_snapshot().await;
  old_operation.abort_transaction().await?;
  operation.close_snapshot(snapshot).await?;
  operation.commit_transaction().await?;

  operation.begin_transaction()?;
  let new: TupleRef = operation.insert_row(DataLineId::new(75), b"new").await?;
  let reused: Option<TransactionShortId> = operation.transaction_id();
  operation.commit_transaction().await?;
  operation.begin_transaction()?;
  let later: SnapshotId = operation.create_snapshot().await?;
  let hidden_after_reuse: Option<Vec<u8>> = operation.read_row(later, DataLineId::new(75), obsolete).await?;

  let state: async_lock::MutexGuard<'_, crate::manager::DatabaseState> = db.state.lock().await;
  let (header, _): (TupleHeader_DATA, Vec<u8>) = state.tables[&DataLineId::new(75)].read(address).await?;
  let overlapping: bool = state.transactions.overlapping();
  let epoch: u32 = state.transactions.epoch();
  //
  //

  assert!(declined.is_err());
  assert!(revoked.is_err());
  assert!(revoked_transaction.is_err());
  assert_eq!(epoch, 1);
  assert!(overlapping);
  let frozen_creator: TransactionShortId = header.created_by_transaction_id;
  assert!(header.flags.created_by_transaction_id_frozen());
  assert_eq!(frozen_creator, creator);

  assert_eq!(hidden_before_cleanup, None);
  assert_eq!(hidden_after_reuse, None);
  assert_eq!(reused, Some(aborted));
  assert_ne!(new, obsolete);
  assert_eq!(visible.as_deref(), Some(b"stable".as_slice()));
  Ok(())
}

/// Проверяет откат вложенной области и видимость строк для снимка, снятого до фиксации автора изменений.
#[tokio::test]
async fn preserves_snapshot_after_commit_and_hides_rolled_back_versions() -> io::Result<()> {
  //
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let root: &std::path::Path = fs.directory();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(root, fs.as_ref())?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 8192, fs.clone()));
  let store: TransactionStore = TransactionStore::create(cache.clone(), TransactionOptions::default()).await?;
  let db: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(store));
  db.register_table(PhysicalTable::create(root, DataLineId::new(75), LineOptions::default(), cache).await?)
    .await?;

  let manager: OperationContextManager = OperationContextManager::default();
  let mut write: OperationContextHandle<'_> = manager.create(db.clone());
  let mut read: OperationContextHandle<'_> = manager.create(db);
  write.begin_transaction()?;
  let old: TupleRef = write.insert_row(DataLineId::new(75), b"old").await?;
  write.commit_transaction().await?;

  //
  //
  write.begin_transaction()?;
  let write_snapshot: SnapshotId = write.create_snapshot().await?;
  write.savepoint("before_change").await?;
  write.begin_subtransaction().await?;
  let aborted: TupleRef = write.update_row(write_snapshot, DataLineId::new(75), old, b"aborted").await?;
  write.commit_subtransaction().await?;
  write.rollback_to_savepoint("before_change").await?;
  let restored: Option<Vec<u8>> = write.read_row(write_snapshot, DataLineId::new(75), old).await?;

  let new: TupleRef = write.update_row(write_snapshot, DataLineId::new(75), old, b"new").await?;
  read.begin_transaction()?;
  let concurrent: SnapshotId = read.create_snapshot().await?;
  write.commit_transaction().await?;

  let previous: Option<Vec<u8>> = read.read_row(concurrent, DataLineId::new(75), old).await?;
  let concurrent_new: Option<Vec<u8>> = read.read_row(concurrent, DataLineId::new(75), new).await?;
  let later: SnapshotId = read.create_snapshot().await?;
  let later_old: Option<Vec<u8>> = read.read_row(later, DataLineId::new(75), old).await?;
  let later_new: Option<Vec<u8>> = read.read_row(later, DataLineId::new(75), new).await?;
  let later_aborted: Option<Vec<u8>> = read.read_row(later, DataLineId::new(75), aborted).await?;
  //
  //

  assert_eq!(restored.as_deref(), Some(b"old".as_slice()));
  assert_eq!(previous.as_deref(), Some(b"old".as_slice()));
  assert_eq!(concurrent_new, None);

  assert_eq!(later_old, None);
  assert_eq!(later_new.as_deref(), Some(b"new".as_slice()));
  assert_eq!(later_aborted, None);
  Ok(())
}

/// Проверяет передачу операционной отменённой задачи в очередь и повтор очистки после её отмены.
#[tokio::test]
async fn canceled_task_and_cleanup_preserve_operation_for_retry() -> io::Result<()> {
  //
  use std::{
    future::{Future, pending, poll_fn},
    task::Poll,
  };

  let fs: Arc<MemoryFileSystem> = Arc::default();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref())?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs));
  let transactions: TransactionStore = TransactionStore::create(
    cache,
    TransactionOptions { segment_size_bytes: 1024, ..TransactionOptions::default() },
  )
  .await?;
  let db: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(transactions));
  let manager: OperationContextManager = OperationContextManager::default();
  let mut request: std::pin::Pin<Box<_>> = Box::pin(manager.execute(
    db.clone(),
    async |operation: &mut crate::OperationContext| -> io::Result<()> {
      operation.begin_transaction()?;
      operation.create_snapshot().await?;
      pending::<()>().await;
      Ok(())
    },
  ));

  //
  //
  poll_fn(|cx: &mut std::task::Context<'_>| {
    assert!(request.as_mut().poll(cx).is_pending());
    Poll::Ready(())
  })
  .await;
  drop(request);
  let state: async_lock::MutexGuard<'_, crate::manager::DatabaseState> = db.state.lock().await;
  let before: usize = state.snapshots.len();
  let mut cleanup: std::pin::Pin<Box<_>> = Box::pin(manager.reap_abandoned());
  poll_fn(|cx: &mut std::task::Context<'_>| {
    assert!(cleanup.as_mut().poll(cx).is_pending());
    Poll::Ready(())
  })
  .await;
  drop(cleanup);
  drop(state);
  manager.reap_abandoned().await?;
  let after: usize = db.state.lock().await.snapshots.len();
  //
  //

  assert_eq!(before, 1);
  assert_eq!(after, 0);
  Ok(())
}

/// Проверяет, что одинаковые ссылки на кортежи выбирают разные линии по переданному идентификатору.
#[tokio::test]
async fn tuple_references_are_resolved_within_selected_data_line() -> io::Result<()> {
  //
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let root: &std::path::Path = fs.directory();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(root, fs.as_ref())?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 8192, fs.clone()));
  let transactions: TransactionStore = TransactionStore::create(
    cache.clone(),
    TransactionOptions { segment_size_bytes: 1024, ..TransactionOptions::default() },
  )
  .await?;
  let first_id: DataLineId = DataLineId::new(75);
  let second_id: DataLineId = DataLineId::new(76);
  let first_table: PhysicalTable = PhysicalTable::create(root, first_id, LineOptions::default(), cache.clone()).await?;
  let second_table: PhysicalTable = PhysicalTable::create(root, second_id, LineOptions::default(), cache).await?;
  let db: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(transactions));
  db.register_table(first_table).await?;
  db.register_table(second_table).await?;
  let manager: OperationContextManager = OperationContextManager::default();
  let mut operation: OperationContextHandle<'_> = manager.create(db);
  operation.begin_transaction()?;
  let first: TupleRef = operation.insert_row(first_id, b"first").await?;
  let second: TupleRef = operation.insert_row(second_id, b"second").await?;
  let snapshot: SnapshotId = operation.create_snapshot().await?;

  //
  //
  let first_body: Option<Vec<u8>> = operation.read_row(snapshot, first_id, first).await?;
  let second_body: Option<Vec<u8>> = operation.read_row(snapshot, second_id, first).await?;
  let missing: io::Error = operation.read_row(snapshot, DataLineId::new(77), first).await.unwrap_err();
  //
  //

  assert_eq!(first, second);
  assert_eq!(first_body.as_deref(), Some(b"first".as_slice()));
  assert_eq!(second_body.as_deref(), Some(b"second".as_slice()));
  assert_eq!(db7_err::find_db_error(&missing).unwrap().code(), db7_err::ErrorCode::UnknownTable);
  operation.close().await?;
  Ok(())
}
