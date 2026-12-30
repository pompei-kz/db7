//! Владение операционными и общим состоянием БД.
//!
//! Задача единолично владеет своей операционной; менеджер получает её обратно для очистки.
//! Общее состояние БД сериализует публикацию транзакций и снимков.

use db7_err::p;

use std::{
  collections::{BTreeMap, BTreeSet},
  io,
  sync::{Arc, Mutex, MutexGuard},
};

use async_lock::Mutex as AsyncMutex;
use db7_database::Database;
use db7_segment_cache_mirror::SegmentCacheMirror;
use db7_storage::{DataLineId, PhysicalTable};
use db7_tr::{TransactionShortId, TransactionStore};

use crate::{OperationContext, OperationContextHandle, OperationContextId, Snapshot, SnapshotId};

/// Общие ресурсы одной БД для её операционных.
#[rustfmt::skip]
pub struct OperationDatabase {

  /// Зеркало и общие параметры БД.
  pub(crate) cache: Arc<SegmentCacheMirror>,

  /// Состояние ресурсов под общей асинхронной блокировкой.
  pub(crate) state: AsyncMutex<DatabaseState>,
}

/// Ресурсы, изменения которых синхронизируются для всех операционных БД.
#[rustfmt::skip]
pub(crate) struct DatabaseState {

  /// Хранилище исходов транзакций.
  pub(crate) transactions: TransactionStore,

  /// Открытые таблицы с заголовками версий.
  pub(crate) tables: BTreeMap<DataLineId, PhysicalTable>,

  /// Активные корневые транзакции и их операционные.
  pub(crate) roots: BTreeMap<TransactionShortId, OperationContextId>,

  /// Операционные с принудительно отменённой логической транзакцией.
  pub(crate) revoked: BTreeSet<OperationContextId>,

  /// Зарегистрированные снимки.
  pub(crate) snapshots: BTreeMap<SnapshotId, Snapshot>,

  /// Следующий ID снимка.
  pub(crate) next_snapshot: SnapshotId,
}

impl OperationDatabase {
  /// Принимает монопольно открытое хранилище транзакций и использует его зеркало.
  pub fn new(transactions: TransactionStore) -> Self {
    //
    Self {
      cache: transactions.segment_cache().clone(),
      state: AsyncMutex::new(DatabaseState {
        transactions,
        tables: BTreeMap::new(),
        roots: BTreeMap::new(),
        revoked: BTreeSet::new(),
        snapshots: BTreeMap::new(),
        next_snapshot: 0,
      }),
    }
  }

  /// Возвращает общие параметры БД.
  pub fn database(&self) -> &Database {
    //
    self.cache.database()
  }

  /// Передаёт открытую таблицу в общий реестр операционных.
  pub async fn register_table(&self, table: PhysicalTable) -> io::Result<()> {
    //
    if !table.has_row_versions() {
      return Err(db7_err::with_parameter(
        db7_err::new(
          p!(yKir5wXGgR),
          db7_err::ErrorCode::TableHasNoRowVersionHeaders,
          io::ErrorKind::InvalidInput,
          "table has no row version headers",
        ),
        db7_err::ErrorParameter::Unsigned { name: "table_id", value: table.id().get().into() },
      ));
    }
    if !Arc::ptr_eq(table.segment_cache(), &self.cache) {
      return Err(db7_err::with_parameter(
        db7_err::new(
          p!(wRx67lKcFb),
          db7_err::ErrorCode::TableUsesAnotherSegmentCache,
          io::ErrorKind::InvalidInput,
          "table uses another segment cache",
        ),
        db7_err::ErrorParameter::Unsigned { name: "table_id", value: table.id().get().into() },
      ));
    }
    let table_id: DataLineId = table.id();
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = self.state.lock().await;
    let entry: std::collections::btree_map::Entry<'_, DataLineId, PhysicalTable> = state.tables.entry(table_id);
    if let std::collections::btree_map::Entry::Vacant(entry) = entry {
      entry.insert(table);
      Ok(())
    } else {
      Err(db7_err::with_parameter(
        db7_err::new(
          p!(OEYVml0Pum),
          db7_err::ErrorCode::TableIsAlreadyRegistered,
          io::ErrorKind::AlreadyExists,
          "table is already registered",
        ),
        db7_err::ErrorParameter::Unsigned { name: "table_id", value: table_id.get().into() },
      ))
    }
  }

  /// Сбрасывает все сегменты БД под общим барьером изменений.
  pub async fn flush(&self) -> io::Result<()> {
    //
    let _state: async_lock::MutexGuard<'_, DatabaseState> = self.state.lock().await;
    self.cache.flush_all().await
  }
}

/// Реестр операционных сервера в ОЗУ.
#[derive(Default)]
#[rustfmt::skip]
pub struct OperationContextManager {

  /// Выданные операционные и следующий идентификатор.
  registry: Mutex<Registry>,

  /// Последовательная очистка возвращённых операционных.
  cleanup_lock: AsyncMutex<()>,
}

/// Индекс размещённых операционных.
#[derive(Default)]
#[rustfmt::skip]
struct Registry {

  /// Следующий ID операционной.
  next_id: OperationContextId,

  /// Операционные, возвращённые владельцами для очистки.
  abandoned: BTreeMap<OperationContextId, OperationContext>,
}

impl OperationContextManager {
  /// Создаёт операционную с единственным владельцем для одной задачи.
  ///
  /// Владелец не клонируется и должен быть закрыт после работы. Если он сброшен
  /// раньше, операционная поступает в очередь очистки менеджера.
  pub fn create(&self, database: Arc<OperationDatabase>) -> OperationContextHandle<'_> {
    //
    let mut registry: MutexGuard<'_, Registry> = self.registry.lock().expect("operation context registry poisoned");
    let id: OperationContextId = registry.next_id;
    registry.next_id = id.checked_add(1).expect("operation context ID exhausted");
    OperationContextHandle::new(OperationContext::new(id, database), self)
  }

  /// Выполняет запрос в операционной, принадлежащей только этой задаче.
  /// При отмене задачи операционная передаётся менеджеру для последующей очистки.
  pub async fn execute<T>(
    &self,
    database: Arc<OperationDatabase>,
    request: impl AsyncFnOnce(&mut OperationContext) -> io::Result<T>,
  ) -> io::Result<T> {
    //
    self.reap_abandoned().await?;
    let database_root: std::path::PathBuf = database.database().root().to_path_buf();
    let mut operation: OperationContextHandle<'_> = self.create(database);
    let result: io::Result<T> = request(&mut operation).await.map_err(|error: io::Error| {
      db7_err::with_parameters(
        db7_err::with_operation(p!(E4q3Pm7rYD), error, "выполнение запроса в операционной"),
        [
          db7_err::ErrorParameter::Unsigned { name: "context_id", value: operation.id() },
          db7_err::ErrorParameter::Path { name: "database_root", value: database_root },
        ],
      )
    });
    operation.close().await?;
    result
  }

  /// Закрывает возвращённые операционные; вызывается также при завершении сервера.
  /// При ошибке или отмене очистки операционная остаётся в очереди для повтора.
  pub async fn reap_abandoned(&self) -> io::Result<()> {
    //
    let _cleanup: async_lock::MutexGuard<'_, ()> = self.cleanup_lock.lock().await;
    loop {
      let context: Option<OperationContext> = self
        .registry
        .lock()
        .expect("operation context registry poisoned")
        .abandoned
        .pop_first()
        .map(|(_, context): (OperationContextId, OperationContext)| context);
      match context {
        Some(context) => OperationContextHandle::new(context, self).close().await?,
        None => return Ok(()),
      }
    }
  }

  pub(crate) fn abandon(&self, context: OperationContext) {
    //
    let mut registry: MutexGuard<'_, Registry> = self.registry.lock().expect("operation context registry poisoned");
    registry.abandoned.insert(context.id(), context);
  }
}
