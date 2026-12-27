//! Владение операционными и общим состоянием БД.
//!
//! Менеджер хранит операционные в памяти, а состояние БД сериализует публикацию транзакций и снимков.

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

use crate::{OperationContext, OperationContextGuard, OperationContextHandle, OperationContextId, Snapshot, SnapshotId};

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
    self.cache.database()
  }

  /// Передаёт открытую таблицу в общий реестр операционных.
  pub async fn register_table(&self, table: PhysicalTable) -> io::Result<()> {
    if !table.has_row_versions() {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "table has no row version headers"));
    }
    if !Arc::ptr_eq(table.segment_cache(), &self.cache) {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "table uses another segment cache"));
    }
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = self.state.lock().await;
    let entry: std::collections::btree_map::Entry<'_, DataLineId, PhysicalTable> = state.tables.entry(table.id());
    if let std::collections::btree_map::Entry::Vacant(entry) = entry {
      entry.insert(table);
      Ok(())
    } else {
      Err(io::Error::new(io::ErrorKind::AlreadyExists, "table is already registered"))
    }
  }

  /// Сбрасывает все сегменты БД под общим барьером изменений.
  pub async fn flush(&self) -> io::Result<()> {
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
}

/// Индекс размещённых операционных.
#[derive(Default)]
#[rustfmt::skip]
struct Registry {

  /// Следующий ID операционной.
  next_id: OperationContextId,

  /// Размещённые операционные.
  contexts: BTreeMap<OperationContextId, OperationContextHandle>,

  /// Операционные прерванных задач, которые ещё нужно закрыть.
  abandoned: BTreeSet<OperationContextId>,
}

impl OperationContextManager {
  /// Создаёт отдельную операционную для задачи сервера.
  pub fn create(&self, database: Arc<OperationDatabase>) -> OperationContextHandle {
    let mut registry: MutexGuard<'_, Registry> = self.registry.lock().expect("operation context registry poisoned");
    let id: OperationContextId = registry.next_id;
    registry.next_id = id.checked_add(1).expect("operation context ID exhausted");
    let context: OperationContextHandle = Arc::new(AsyncMutex::new(OperationContext::new(id, database)));
    registry.contexts.insert(id, context.clone());
    context
  }

  /// Выполняет запрос в отдельной операционной. Прерванная задача оставляет её в очереди очистки.
  pub async fn execute<T>(
    &self,
    database: Arc<OperationDatabase>,
    request: impl AsyncFnOnce(&mut OperationContext) -> io::Result<T>,
  ) -> io::Result<T> {
    self.reap_abandoned().await?;
    let context: OperationContextHandle = self.create(database);
    let mut operation: OperationContextGuard<'_> = context.lock().await;
    let mut cleanup: RequestCleanup<'_> = RequestCleanup {
      manager: self,
      id: Some(operation.id()),
    };
    let result: io::Result<T> = request(&mut operation).await;
    drop(operation);
    self.close(cleanup.id.expect("registered context")).await?;
    cleanup.id = None;
    result
  }

  /// Закрывает операционные отменённых задач. Сервер может вызвать при завершении работы.
  pub async fn reap_abandoned(&self) -> io::Result<()> {
    let ids: Vec<OperationContextId> = self
      .registry
      .lock()
      .expect("operation context registry poisoned")
      .abandoned
      .iter()
      .copied()
      .collect();
    for id in ids {
      match self.close(id).await {
        Ok(()) => (),
        Err(error) if error.kind() == io::ErrorKind::NotFound => (),
        Err(error) => return Err(error),
      }
    }
    Ok(())
  }

  /// Закрывает операционную после успешной отмены незавершённых изменений.
  /// При ошибке операционная остаётся в реестре для повторной очистки.
  pub async fn close(&self, id: OperationContextId) -> io::Result<()> {
    let context: OperationContextHandle = self
      .registry
      .lock()
      .expect("operation context registry poisoned")
      .contexts
      .get(&id)
      .cloned()
      .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "unknown operation context"))?;
    context.lock().await.close().await?;
    let mut registry: MutexGuard<'_, Registry> = self.registry.lock().expect("operation context registry poisoned");
    registry.contexts.remove(&id);
    registry.abandoned.remove(&id);
    Ok(())
  }
}

/// Ставит прерванную серверную задачу в очередь асинхронной очистки.
#[rustfmt::skip]
struct RequestCleanup<'a> {

  /// Менеджер, владеющий операционной.
  manager: &'a OperationContextManager,

  /// Операционная задачи до подтверждённого закрытия.
  id: Option<OperationContextId>,
}

impl Drop for RequestCleanup<'_> {
  fn drop(&mut self) {
    if let Some(id) = self.id {
      let mut registry: MutexGuard<'_, Registry> = self.manager.registry.lock().expect("operation context registry poisoned");
      if registry.contexts.contains_key(&id) {
        registry.abandoned.insert(id);
      }
    }
  }
}
