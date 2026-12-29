//! Сквозные проверки операционной в файловой системе ОЗУ.
//!
//! Проверяют отложенную выдачу ID, видимость версий и повторное открытие после штатного сброса.

use std::{io, sync::Arc};

use db7_common::ByteOrder;
use db7_fs::{FileMode, FileSystem, MemoryFileSystem, StorageFile};
use db7_segment_cache_mirror::SegmentCacheMirror;
use db7_storage::{ColumnType, ColumnValue, DataLineId, LineOptions, PhysicalTable, RowVersionHeader_DATA, SegmentIndex, TableSchema};
use db7_tr::{TransactionOptions, TransactionShortId, TransactionState, TransactionStore};
use db7_wal::{Wal, WalOptions, WalRecord};

use crate::{OperationContextGuard, OperationContextHandle, OperationContextManager, OperationDatabase, RowVersionRef, SnapshotId};

#[path = "operation_context_for_tests.rs"]
mod support;

use support::{int_pair, two_int_columns};

/// Проверяет асинхронную работу WAL, транзакций и таблицы с реальными файлами и их повторное открытие.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn real_file_system__reopens_wal_transactions_and_table() -> io::Result<()> {

  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let root: &std::path::Path = directory.path();
  let fs: Arc<db7_fs::OsFileSystem> = Arc::new(db7_fs::OsFileSystem::new());
  #[cfg(target_os = "linux")]
  if std::env::var_os("DB7_REQUIRE_IO_URING").is_some() {
    assert_eq!(fs.backend(), db7_fs::OsBackend::IoUring);
  }
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::create(root, Default::default(), fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 8192, fs.clone()));
  let mut wal: Wal = Wal::create_for_database(WalOptions::default(), cache.clone()).await?;
  let mut transactions: TransactionStore = TransactionStore::create(cache.clone(), TransactionOptions::default()).await?;
  let mut table: PhysicalTable = PhysicalTable::create(root, DataLineId::new(75), LineOptions::default(), cache.clone()).await?;
  let creator: TransactionShortId = transactions.begin_short(None).await?;
  let address: RowVersionRef = table.append(creator, b"payload").await?;
  let record: WalRecord = WalRecord::DemoBytes(b"log".to_vec());

  //
  //
  let position: db7_wal::WalRecordRef_DATA = wal.append(&record).await?;
  wal.sync().await?;
  table.flush().await?;
  transactions.set_state_short(creator, TransactionState::Committed).await?;
  drop((wal, transactions, table, cache));
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open(root, fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 8192, fs));
  let wal: Wal = Wal::open_for_database(cache.clone()).await?;
  let transactions: TransactionStore = TransactionStore::open(cache.clone()).await?;
  let table: PhysicalTable = PhysicalTable::open(root, DataLineId::new(75), cache).await?;
  let (header, body): (RowVersionHeader_DATA, Vec<u8>) = table.read(address).await?;
  let recovered: Option<(WalRecord, db7_wal::WalRecordRef_DATA)> = wal.read_next(position).await?;
  let state: TransactionState = transactions.state_short(creator).await?;
  //
  //

  let actual_creator: TransactionShortId = header.created_by_transaction_id;
  assert_eq!(actual_creator, creator);
  assert_eq!(body, b"payload");
  assert_eq!(recovered.unwrap().0, record);
  assert_eq!(state, TransactionState::Committed);
  Ok(())
}

/// Проверяет снимок, замену строки новой версией, долговечность фиксации и видимость при переоткрытии.
#[tokio::test]
async fn updates_version_and_reopens_after_commit() -> io::Result<()> {
  //
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let root: &std::path::Path = fs.directory();
  let data_line_id: DataLineId = DataLineId::new(75);
  let original: RowVersionRef = RowVersionRef { data_line_id, segment: SegmentIndex(0), tuple_index: 0 };

  let second: RowVersionRef = RowVersionRef { tuple_index: 1, ..original };

  // Подготовка 1. Создаём WAL, структуру таблицы и две исходные строки в файловой системе ОЗУ.
  {
    let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(root, fs.as_ref()).await?);
    let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));
    let _wal: Wal = Wal::create_for_database(WalOptions { segment_size_bytes: 1024, ..WalOptions::default() }, cache.clone()).await?;

    let mut transactions: TransactionStore = TransactionStore::create(cache.clone(),
                                                                      TransactionOptions { segment_size_bytes: 1024,
                                                                                           ..TransactionOptions::default() }).await?;
    let mut table: PhysicalTable = PhysicalTable::create(root,
                                                         data_line_id,
                                                         LineOptions { segment_size_bytes: 1024, ..LineOptions::default() },
                                                         cache).await?;

    fs.write(table.structure_path(), two_int_columns().encode()?)?;

    let creator: TransactionShortId = transactions.begin_short(None)
                                                  .await?;
    table.append(creator, &int_pair(10, -20)?)
         .await?;
    table.append(creator, &int_pair(30, 40)?)
         .await?;
    table.flush()
         .await?;
    transactions.set_state_short(creator, TransactionState::Committed)
                .await?;
  }

  // Подготовка 2. Открываем подготовленные файлы через новое зеркало и создаём операционную.
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(root, fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));
  let mut wal: Wal = Wal::open_for_database(cache.clone()).await?;
  let transactions: TransactionStore = TransactionStore::open(cache.clone()).await?;
  let table: PhysicalTable = PhysicalTable::open(root, data_line_id, cache).await?;
  let columns: Vec<ColumnType> = TableSchema::decode_columns(&fs.read(table.structure_path())?)?;
  let schema: TableSchema<'_> = TableSchema::new(&columns);
  let order: ByteOrder = table.line()
                              .metadata()
                              .data_byte_order;
  let db: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(transactions));
  db.register_table(table)
    .await?;

  let manager: OperationContextManager = OperationContextManager::default();
  let context: OperationContextHandle = manager.create(db.clone());
  let mut operation: OperationContextGuard<'_> = context.lock()
                                                        .await;

  //
  //
  operation.begin_transaction()?;
  let snapshot: SnapshotId = operation.create_snapshot()
                                      .await?;
  let original_body: Vec<u8> = operation.read_row(snapshot, original)
                                        .await?
                                        .expect("original row is visible");
  let second_body: Vec<u8> = operation.read_row(snapshot, second)
                                      .await?
                                      .expect("second row is visible");
  let lazy: Option<TransactionShortId> = operation.transaction_id();

  let replacement: RowVersionRef = operation.update_row(snapshot, original, &int_pair(10, -21)?)
                                            .await?;
  let tx: TransactionShortId = operation.transaction_id()
                                        .expect("update allocates an ID");
  operation.close_snapshot(snapshot)
           .await?;
  operation.commit_transaction()
           .await?;
  wal.checkpoint(async || Ok(()))
     .await?;
  drop(wal);
  let context_id: u64 = operation.id();
  drop(operation);
  manager.close(context_id)
         .await?;
  drop(context);
  drop(db);

  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(root, fs.as_ref()).await?);

  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));
  let table: PhysicalTable = PhysicalTable::open(root, data_line_id, cache.clone()).await?;
  let (old_header, old_body): (RowVersionHeader_DATA, Vec<u8>) = table.read(original)
                                                                      .await?;
  let (new_header, new_body): (RowVersionHeader_DATA, Vec<u8>) = table.read(replacement)
                                                                      .await?;
  let transactions: TransactionStore = TransactionStore::open(cache.clone()).await?;
  let committed: TransactionState = transactions.state_short(tx)
                                                .await?;
  let reopened: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(transactions));
  reopened.register_table(table)
          .await?;
  let context: OperationContextHandle = manager.create(reopened);
  let mut operation: OperationContextGuard<'_> = context.lock()
                                                        .await;
  operation.begin_transaction()?;
  let snapshot: SnapshotId = operation.create_snapshot()
                                      .await?;
  let invisible: Option<Vec<u8>> = operation.read_row(snapshot, original)
                                            .await?;
  let visible: Option<Vec<u8>> = operation.read_row(snapshot, replacement)
                                          .await?;
  let unchanged: Option<Vec<u8>> = operation.read_row(snapshot, second)
                                            .await?;
  let reopened_id: u64 = operation.id();
  drop(operation);
  manager.close(reopened_id)
         .await?;
  //
  //

  assert_eq!(columns, [ColumnType::Int32; 2]);
  assert_eq!(schema.decode_tuple_body(order, &original_body)?,
             [ColumnValue::Int32(10), ColumnValue::Int32(-20)]);
  assert_eq!(schema.decode_tuple_body(order, &second_body)?,
             [ColumnValue::Int32(30), ColumnValue::Int32(40)]);
  assert_eq!(lazy, None);
  assert_ne!(original, replacement);
  assert_eq!(committed, TransactionState::Committed);

  assert_eq!(schema.decode_tuple_body(order, &old_body)?,
             [ColumnValue::Int32(10), ColumnValue::Int32(-20)]);
  let invalidated_by: Option<TransactionShortId> = old_header.invalidated_by_transaction_id;
  assert_eq!(invalidated_by, Some(tx));
  assert_eq!(schema.decode_tuple_body(order, &new_body)?,
             [ColumnValue::Int32(10), ColumnValue::Int32(-21)]);
  let created_by: TransactionShortId = new_header.created_by_transaction_id;
  assert_eq!(created_by, tx);
  assert_eq!(invisible, None);
  assert_eq!(schema.decode_tuple_body(order, &visible.expect("replacement is visible"))?,
             [ColumnValue::Int32(10), ColumnValue::Int32(-21)]);
  assert_eq!(schema.decode_tuple_body(order, &unchanged.expect("second row is still visible"))?,
             [ColumnValue::Int32(30), ColumnValue::Int32(40)]);
  Ok(())
}

/// Проверяет контекст операционной и имя отсутствующей точки сохранения в ошибках.
#[tokio::test]
#[rustfmt::skip]
async fn reports_operation_context_and_missing_savepoint_parameters() -> io::Result<()> {

  let fs: Arc<MemoryFileSystem> = Arc::default();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));
  let transactions: TransactionStore = TransactionStore::create(cache,
                                                                TransactionOptions { segment_size_bytes: 1024,
                                                                                     ..TransactionOptions::default() }).await?;
  let db: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(transactions));
  let manager: OperationContextManager = OperationContextManager::default();
  let context: OperationContextHandle = manager.create(db);
  let mut operation: OperationContextGuard<'_> = context.lock()
                                                        .await;
  let context_id: u64 = operation.id();
  operation.begin_transaction()?;

  //
  //
  let duplicate: io::Error = operation.begin_transaction()
                                      .unwrap_err();
  let missing: io::Error = operation.rollback_to_savepoint("missing")
                                    .await
                                    .unwrap_err();
  //
  //

  let duplicate: &db7_err::DbError = db7_err::find_db_error(&duplicate).unwrap();
  assert_eq!(duplicate.code(), db7_err::ErrorCode::OperationContextClosedOrAlreadyHasTransaction);
  assert!(duplicate.parameters()
                   .contains(&db7_err::ErrorParameter::Unsigned { name: "context_id", value: context_id }));
  assert!(duplicate.parameters()
                   .contains(&db7_err::ErrorParameter::Unsigned { name: "scope_count", value: 1 }));
  let missing: &db7_err::DbError = db7_err::find_db_error(&missing).unwrap();
  assert_eq!(missing.code(), db7_err::ErrorCode::UnknownSavepoint);
  assert!(missing.parameters()
                 .contains(&db7_err::ErrorParameter::Text { name: "savepoint", value: "missing".into() }));
  Ok(())
}

/// Проверяет остановку выдачи при неизвестном составе таблиц, очистку ссылок и отмену старых снимков до смены эпохи.
#[tokio::test]
#[rustfmt::skip]
async fn freezes_old_creators_and_revokes_blocking_snapshots() -> io::Result<()> {

  let fs: Arc<MemoryFileSystem> = Arc::default();
  let root: &std::path::Path = fs.directory();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(root, fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));
  let mut transactions: TransactionStore = TransactionStore::create(cache.clone(),
                                                                    TransactionOptions { segment_size_bytes: 1024,
                                                                                         ..TransactionOptions::default() }).await?;
  let aborted: TransactionShortId = transactions.begin_short(None)
                                                .await?;
  transactions.set_state_short(aborted, TransactionState::Aborted)
              .await?;
  let creator: TransactionShortId = transactions.begin_short(None)
                                                .await?;
  transactions.set_state_short(creator, TransactionState::Committed)
              .await?;
  drop(transactions);

  let cursor: Box<dyn StorageFile> = fs.open(&root.join("db.meta"), FileMode::ReadWrite).await?;
  let previous: db7_database::TransactionCursor = db7_database::TransactionCursor::load(cursor.as_ref()).await?.unwrap();
  db7_database::TransactionCursor { last: u32::MAX, generation: previous.generation + 1, ..previous }.store(cursor.as_ref()).await?;
  let transactions: TransactionStore = TransactionStore::open(cache.clone()).await?;
  let db: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(transactions));
  let mut table: PhysicalTable = PhysicalTable::create(root,
                                                       DataLineId::new(75),
                                                       LineOptions { segment_size_bytes: 1024, ..LineOptions::default() },
                                                       cache).await?;
  let obsolete: RowVersionRef = table.append(aborted, b"aborted")
                                     .await?;
  let address: RowVersionRef = table.append(creator, b"stable")
                                    .await?;
  db.register_table(table)
    .await?;

  let manager: OperationContextManager = OperationContextManager::default();
  let context: OperationContextHandle = manager.create(db.clone());
  let mut operation: OperationContextGuard<'_> = context.lock()
                                                        .await;
  operation.begin_transaction()?;
  let snapshot: SnapshotId = operation.create_snapshot()
                                      .await?;
  let old_context: OperationContextHandle = manager.create(db.clone());
  let mut old_operation: OperationContextGuard<'_> = old_context.lock()
                                                                .await;
  old_operation.begin_transaction()?;
  let old_snapshot: SnapshotId = old_operation.create_snapshot()
                                              .await?;
  db.state
    .lock()
    .await
    .snapshots
    .get_mut(&old_snapshot)
    .unwrap()
    .last_issued_transaction_id = Some(creator);

  //
  //
  let hidden_before_cleanup: Option<Vec<u8>> = operation.read_row(snapshot, obsolete)
                                                        .await?;
  let declined: io::Result<()> = db.maintain_transaction_ids(|_: &[DataLineId]| Ok(false))
                                   .await;
  db.maintain_transaction_ids(|ids: &[DataLineId]| Ok(ids == [DataLineId::new(75)]))
    .await?;
  let visible: Option<Vec<u8>> = operation.read_row(snapshot, address)
                                          .await?;
  let revoked: io::Result<Option<Vec<u8>>> = old_operation.read_row(old_snapshot, address)
                                                          .await;
  let revoked_transaction: io::Result<SnapshotId> = old_operation.create_snapshot()
                                                                 .await;
  old_operation.abort_transaction()
               .await?;
  operation.close_snapshot(snapshot)
           .await?;
  operation.commit_transaction()
           .await?;

  operation.begin_transaction()?;
  let new: RowVersionRef = operation.insert_row(DataLineId::new(75), b"new")
                                    .await?;
  let reused: Option<TransactionShortId> = operation.transaction_id();
  operation.commit_transaction()
           .await?;
  operation.begin_transaction()?;
  let later: SnapshotId = operation.create_snapshot()
                                   .await?;
  let hidden_after_reuse: Option<Vec<u8>> = operation.read_row(later, obsolete)
                                                     .await?;

  let state: async_lock::MutexGuard<'_, crate::manager::DatabaseState> = db.state
                                                                           .lock()
                                                                           .await;
  let (header, _): (RowVersionHeader_DATA, Vec<u8>) = state.tables[&DataLineId::new(75)].read(address)
                                                                                        .await?;
  let overlapping: bool = state.transactions
                               .overlapping();
  let epoch: u32 = state.transactions
                        .epoch();
  //
  //

  assert!(declined.is_err());
  assert!(revoked.is_err());
  assert!(revoked_transaction.is_err());
  assert_eq!(epoch, 1);
  assert!(overlapping);
  let frozen_creator: TransactionShortId = header.created_by_transaction_id;
  assert!(header.flags
                .created_by_transaction_id_frozen());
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
#[rustfmt::skip]
async fn preserves_snapshot_after_commit_and_hides_rolled_back_versions() -> io::Result<()> {

  let fs: Arc<MemoryFileSystem> = Arc::default();
  let root: &std::path::Path = fs.directory();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(root, fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 8192, fs.clone()));
  let store: TransactionStore = TransactionStore::create(cache.clone(), TransactionOptions::default()).await?;
  let db: Arc<OperationDatabase> = Arc::new(OperationDatabase::new(store));
  db.register_table(PhysicalTable::create(root, DataLineId::new(75), LineOptions::default(), cache).await?)
    .await?;

  let manager: OperationContextManager = OperationContextManager::default();
  let writer: OperationContextHandle = manager.create(db.clone());
  let reader: OperationContextHandle = manager.create(db);
  let mut write: OperationContextGuard<'_> = writer.lock()
                                                   .await;
  let mut read: OperationContextGuard<'_> = reader.lock()
                                                  .await;
  write.begin_transaction()?;
  let old: RowVersionRef = write.insert_row(DataLineId::new(75), b"old")
                                .await?;
  write.commit_transaction()
       .await?;

  //
  //
  write.begin_transaction()?;
  let write_snapshot: SnapshotId = write.create_snapshot()
                                        .await?;
  write.savepoint("before_change")
       .await?;
  write.begin_subtransaction()
       .await?;
  let aborted: RowVersionRef = write.update_row(write_snapshot, old, b"aborted")
                                    .await?;
  write.commit_subtransaction()
       .await?;
  write.rollback_to_savepoint("before_change")
       .await?;
  let restored: Option<Vec<u8>> = write.read_row(write_snapshot, old)
                                       .await?;

  let new: RowVersionRef = write.update_row(write_snapshot, old, b"new")
                                .await?;
  read.begin_transaction()?;
  let concurrent: SnapshotId = read.create_snapshot()
                                   .await?;
  write.commit_transaction()
       .await?;

  let previous: Option<Vec<u8>> = read.read_row(concurrent, old)
                                      .await?;
  let concurrent_new: Option<Vec<u8>> = read.read_row(concurrent, new)
                                            .await?;
  let later: SnapshotId = read.create_snapshot()
                              .await?;
  let later_old: Option<Vec<u8>> = read.read_row(later, old)
                                       .await?;
  let later_new: Option<Vec<u8>> = read.read_row(later, new)
                                       .await?;
  let later_aborted: Option<Vec<u8>> = read.read_row(later, aborted)
                                           .await?;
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
