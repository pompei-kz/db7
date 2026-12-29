//! Проверки сегментного хранилища транзакций.
//!
//! Используют файловую систему в памяти и моделируют сбои при выдаче идентификаторов.

use std::sync::atomic::Ordering;

use db7_database::{Database, DatabaseFilePrefixes};
use db7_fs::MemoryFileSystem;

use super::*;

#[path = "transaction_store_for_tests.rs"]
mod support;

use support::{FailingFileSystem, test_options};

/// Проверяет раскладку состояний и родителей через границы байтов и файлов при бюджете в один сегмент.
#[tokio::test]
#[rustfmt::skip]
async fn packs_states_and_parents_and_reopens_without_reusing_ids() -> io::Result<()> {

  let fs: Arc<MemoryFileSystem> = Arc::default();
  let prefixes: DatabaseFilePrefixes = DatabaseFilePrefixes { transaction_prefix: "сделки".into(), wal_prefix: "WL".into() };
  Database::create(fs.directory(), prefixes, fs.as_ref()).await?;
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 4, fs.clone()));
  let mut store: TransactionStore = TransactionStore::create(cache.clone(), test_options()).await?;
  let unissued: TransactionFullId = TransactionFullId { epoch: 0, short_id: TransactionShortId::new(1).unwrap() };

  //
  //
  let active_before_issue: io::Result<TransactionState> = store.state(unissued)
                                                               .await;
  let invalid_parent: io::Result<TransactionFullId> = store.begin(Some(unissued))
                                                           .await;
  let parent: TransactionFullId = store.begin(None)
                                       .await?;
  let child: TransactionFullId = store.begin(Some(parent))
                                      .await?;
  let aborted: TransactionFullId = store.begin(None)
                                        .await?;
  let mut last: TransactionFullId = aborted;
  for _ in 4..=16 {
    last = store.begin(None)
                .await?;
  }

  store.set_state(parent, TransactionState::Committed)
       .await?;
  store.set_state(child, TransactionState::SubCommitted)
       .await?;
  store.set_state(aborted, TransactionState::Aborted)
       .await?;
  let no_parent: io::Result<()> = store.set_state(last, TransactionState::SubCommitted)
                                       .await;
  store.set_state(last, TransactionState::Committed)
       .await?;
  let forbidden: io::Result<()> = store.set_state(parent, TransactionState::Aborted)
                                       .await;
  let duplicate: io::Result<TransactionStore> = TransactionStore::open(cache.clone()).await;
  drop(store);

  let mut reopened: TransactionStore = TransactionStore::open(cache).await?;
  let next: TransactionFullId = reopened.begin(None)
                                        .await?;
  //
  //

  let unissued_error: io::Error = active_before_issue.unwrap_err();
  let unissued_detail: &db7_err::DbError = db7_err::find_db_error(&unissued_error).unwrap();
  assert_eq!(unissued_detail.code(),
             db7_err::ErrorCode::TransactionIdIsNotIssuedInTheCurrentEpoch);
  assert!(unissued_detail.parameters()
                         .contains(&db7_err::ErrorParameter::Unsigned { name: "transaction_id", value: 1 }));
  assert!(invalid_parent.is_err());
  let forbidden_error: io::Error = forbidden.unwrap_err();
  let forbidden_detail: &db7_err::DbError = db7_err::find_db_error(&forbidden_error).unwrap();
  assert_eq!(forbidden_detail.code(), db7_err::ErrorCode::InvalidTransactionStateTransition);
  assert!(forbidden_detail.parameters()
                          .contains(&db7_err::ErrorParameter::Text { name: "current_state", value: "Committed".into() }));
  assert!(forbidden_detail.parameters()
                          .contains(&db7_err::ErrorParameter::Text { name: "target_state", value: "Aborted".into() }));
  assert!(no_parent.is_err());
  assert!(duplicate.is_err());
  assert_eq!(parent, unissued);
  assert_eq!(next.short_id
                 .get(),
             17);

  assert_eq!(reopened.state(parent)
                     .await?,
             TransactionState::Committed);
  assert_eq!(reopened.state(child)
                     .await?,
             TransactionState::SubCommitted);
  assert_eq!(reopened.state(aborted)
                     .await?,
             TransactionState::Aborted);
  assert_eq!(reopened.state(last)
                     .await?,
             TransactionState::Committed);
  assert_eq!(reopened.state(next)
                     .await?,
             TransactionState::InProgress);
  assert_eq!(reopened.parent(parent)
                     .await?,
             None);
  assert_eq!(reopened.parent(child)
                     .await?,
             Some(parent.short_id));

  assert_eq!(fs.read(fs.directory()
                       .join("сделки.state.0"))?,
             [0b1011_0100, 0, 0, 0]);
  assert_eq!(fs.read(fs.directory()
                       .join("сделки.state.1"))?,
             [1, 0, 0, 0]);
  assert_eq!(fs.read(fs.directory()
                       .join("сделки.parent.2"))?,
             1u32.to_le_bytes());
  assert!(TransactionShortId::new(0).is_none());
  assert!(TransactionShortId::new(1).is_some());
  Ok(())
}

/// Проверяет адресацию последнего короткого ID и повторную выдачу после подтверждённого перехода эпохи.
#[tokio::test]
#[rustfmt::skip]
async fn requires_reuse_barrier_and_preserves_epoch_after_reopen() -> io::Result<()> {

  let fs: Arc<MemoryFileSystem> = Arc::default();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 4, fs.clone()));
  let mut store: TransactionStore = TransactionStore::create(cache.clone(), test_options()).await?;
  let old: TransactionFullId = store.begin(None)
                                    .await?;
  store.set_state(old, TransactionState::Committed)
       .await?;
  fs.write(fs.directory()
             .join("tr.state.268435455"),
           [0; 4])?;
  store.publish(0, TransactionShortId::new(u32::MAX - 1))
       .await?;

  //
  //
  let max_id: TransactionFullId = store.begin(None)
                                       .await?;
  let exhausted: io::Result<TransactionFullId> = store.begin(None)
                                                      .await;
  let blocked: io::Result<u32> = store.advance_epoch(|_: u32| Ok(false))
                                      .await;
  let epoch: u32 = store.advance_epoch(|epoch: u32| Ok(epoch == 0))
                        .await?;
  drop(store);

  let mut reopened: TransactionStore = TransactionStore::open(cache.clone()).await?;
  let reused: TransactionFullId = reopened.begin(None)
                                          .await?;
  let outdated: io::Result<TransactionState> = reopened.state(old)
                                                       .await;
  let current: TransactionState = reopened.state(reused)
                                          .await?;
  reopened.publish(u32::MAX, TransactionShortId::new(u32::MAX))
          .await?;
  let overflow: io::Result<u32> = reopened.advance_epoch(|_: u32| Ok(true))
                                          .await;
  //
  //

  assert_eq!(max_id.short_id
                   .get(),
             u32::MAX);
  assert!(exhausted.is_err());
  assert!(blocked.is_err());
  assert!(overflow.is_err());

  assert_eq!(epoch, 1);
  assert_eq!(reused, TransactionFullId { epoch, short_id: old.short_id });
  assert!(outdated.is_err());
  assert_eq!(current, TransactionState::InProgress);
  assert_eq!(fs.read(fs.directory()
                       .join("tr.parent.4294967295"))?,
             [0; 4]);
  assert_eq!(fs.read(fs.directory()
                       .join("tr.state.268435455"))?,
             [0; 4]);
  Ok(())
}

/// Проверяет, что сбой записи сегмента или сбой перед публикацией оставляет неподтверждённый ID доступным для повторной выдачи.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn begin__restores_last_confirmed_boundary_after_io_failure() -> io::Result<()> {

  for fault in [1, 2] {
    let fs: Arc<FailingFileSystem> = Arc::default();
    let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.inner
                                                                                               .directory(),
                                                                                             fs.as_ref()).await?);
    let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 4, fs.clone()));
    let mut store: TransactionStore = TransactionStore::create(cache.clone(), test_options()).await?;
    let confirmed: TransactionFullId = store.begin(None)
                                            .await?;
    store.set_state(confirmed, TransactionState::Committed)
         .await?;
    let pending: TransactionFullId = TransactionFullId { epoch: 0, short_id: TransactionShortId::new(2).unwrap() };
    fs.fault
      .store(fault, Ordering::SeqCst);

    //
    //
    let failure: io::Result<TransactionFullId> = store.begin(Some(confirmed))
                                                      .await;
    let interrupted: io::Result<TransactionFullId> = store.begin(None)
                                                          .await;
    drop(store);
    let mut reopened: TransactionStore = TransactionStore::open(cache).await?;
    let unseen: io::Result<TransactionState> = reopened.state(pending)
                                                       .await;
    let reissued: TransactionFullId = reopened.begin(None)
                                              .await?;
    //
    //

    let error: io::Error = failure.unwrap_err();
    let message: String = error.to_string();
    assert_eq!(&message[10..14], " :: ");
    assert!(interrupted.is_err());
    assert!(unseen.is_err());

    assert_eq!(reissued, pending);
    assert_eq!(reopened.parent(reissued)
                       .await?,
               None);
    assert_eq!(reopened.state(reissued)
                       .await?,
               TransactionState::InProgress);
    assert_eq!(reopened.state(confirmed)
                       .await?,
               TransactionState::Committed);
  }
  Ok(())
}

/// Проверяет доступность верхнего ID после оборачивания, долговечность эпохи и блокировку выдачи средней зоны.
#[tokio::test]
#[rustfmt::skip]
async fn wraps_short_ids_without_retiring_the_high_zone() -> io::Result<()> {

  let fs: Arc<MemoryFileSystem> = Arc::default();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 4, fs.clone()));
  let mut store: TransactionStore = TransactionStore::create(cache.clone(), test_options()).await?;
  fs.write(fs.directory()
             .join("tr.state.268435455"),
           [0; 4])?;
  store.publish(0, TransactionShortId::new(u32::MAX - 1))
       .await?;
  let high: TransactionShortId = store.begin_short(None)
                                      .await?;

  //
  //
  let blocked: io::Result<()> = store.begin_overlap(false)
                                     .await;
  store.begin_overlap(true)
       .await?;
  let last_before_issue: Option<TransactionShortId> = store.last_issued_transaction_id();
  let low: TransactionShortId = store.begin_short(Some(high))
                                     .await?;
  drop(store);

  let mut opened: TransactionStore = TransactionStore::open(cache).await?;
  let previous_state: TransactionState = opened.state_short(high)
                                               .await?;
  let previous_parent: Option<TransactionShortId> = opened.parent_short(low)
                                                          .await?;
  opened.publish(1, TransactionShortId::new(1_288_490_188))
        .await?;
  let middle: io::Result<TransactionShortId> = opened.begin_short(None)
                                                     .await;
  let refusal: io::Result<()> = opened.end_overlap(false)
                                      .await;
  opened.end_overlap(true)
        .await?;
  let retired: io::Result<TransactionState> = opened.state_short(high)
                                                    .await;
  //
  //

  assert!(blocked.is_err());
  assert_eq!(last_before_issue, Some(high));
  assert_eq!(low.get(), 1);
  assert_eq!(opened.epoch(), 1);
  assert_eq!(previous_state, TransactionState::InProgress);
  assert_eq!(previous_parent, Some(high));

  assert!(middle.is_err());
  assert!(refusal.is_err());
  assert!(retired.is_err());
  Ok(())
}

/// Проверяет размер необязательного ID и границы зон при сравнении.
#[test]
fn compares_short_ids_using_rollover_zones() {
  let low: TransactionShortId = TransactionShortId::new(1_288_490_188).unwrap();
  let middle: TransactionShortId = TransactionShortId::new(1_288_490_189).unwrap();
  let high: TransactionShortId = TransactionShortId::new(3_006_477_108).unwrap();
  let below_high: TransactionShortId = TransactionShortId::new(3_006_477_107).unwrap();

  //
  //
  let ordinary: io::Result<std::cmp::Ordering> = low.compare(high, false);
  let wrapped: io::Result<std::cmp::Ordering> = low.compare(high, true);
  let invalid: io::Result<std::cmp::Ordering> = middle.compare(high, true);
  //
  //

  assert_eq!(size_of::<Option<TransactionShortId>>(), 4);
  assert!(TransactionShortId::new(0).is_none());
  assert!(TransactionShortId::new(1).is_some());

  assert!(low.is_low());
  assert!(!middle.is_low());
  assert!(high.is_high());
  assert!(!below_high.is_high());
  assert_eq!(ordinary.unwrap(), std::cmp::Ordering::Less);
  assert_eq!(wrapped.unwrap(), std::cmp::Ordering::Greater);
  assert!(invalid.is_err());
}
