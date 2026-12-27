//! Операционная обработки запросов.
//!
//! Ведёт логическую транзакцию, лениво выдаёт короткие ID и изменяет строки через версии кортежей.

use std::{collections::BTreeSet, io, sync::Arc};

use db7_storage::{DataLineId, PhysicalTable, RowVersionHeader_DATA, RowVersionRef};
use db7_tr::{TransactionShortId, TransactionState};

use crate::{
  OperationContextId, OperationDatabase, Snapshot, SnapshotId,
  manager::DatabaseState,
  visibility::{self, Outcome},
};

/// Состояние одной задачи, работающей с БД.
#[rustfmt::skip]
pub struct OperationContext {

  /// Идентификатор в менеджере сервера.
  id: OperationContextId,

  /// Общие ресурсы БД.
  database: Arc<OperationDatabase>,

  /// Корневая транзакция и открытые вложенные области.
  scopes: Vec<Scope>,

  /// Операция записи прервана и транзакция допускает только отмену.
  rollback_only: bool,

  /// Операционная закрыта менеджером.
  closed: bool,
}

/// Логическая область, которой ID выдаётся при первом изменении.
#[rustfmt::skip]
struct Scope {

  /// Выданный короткий ID.
  id: Option<TransactionShortId>,

  /// Имя точки сохранения, если область создана для отката по имени.
  savepoint: Option<String>,
}

impl OperationContext {
  pub(crate) fn new(id: OperationContextId, database: Arc<OperationDatabase>) -> Self {
    Self {
      id,
      database,
      scopes: Vec::new(),
      rollback_only: false,
      closed: false,
    }
  }

  /// Возвращает идентификатор операционной в менеджере.
  pub fn id(&self) -> OperationContextId {
    self.id
  }

  /// Возвращает уже выданный корневой ID текущей транзакции.
  pub fn transaction_id(&self) -> Option<TransactionShortId> {
    self.scopes.first().and_then(|scope: &Scope| scope.id)
  }

  /// Начинает логическую транзакцию. ID выдаётся при первом изменении.
  pub fn begin_transaction(&mut self) -> io::Result<()> {
    if self.closed || !self.scopes.is_empty() {
      return Err(input("operation context is closed or already has a transaction"));
    }
    self.scopes.push(Scope { id: None, savepoint: None });
    Ok(())
  }

  /// Создаёт и регистрирует снимок текущей транзакции.
  pub async fn create_snapshot(&mut self) -> io::Result<SnapshotId> {
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = self.database.state.lock().await;
    self.check_active(&state)?;
    let active_root_transaction_ids: BTreeSet<TransactionShortId> = state.roots.keys().copied().collect();
    let mut oldest: Option<TransactionShortId> = None;
    for &id in &active_root_transaction_ids {
      if let Some(current) = oldest
        && !id.compare(current, state.transactions.overlapping())?.is_lt()
      {
        continue;
      }
      oldest = Some(id);
    }
    let id: SnapshotId = state.next_snapshot;
    state.next_snapshot = id.checked_add(1).ok_or_else(|| io::Error::other("snapshot ID exhausted"))?;
    let snapshot: Snapshot = Snapshot {
      id,
      owner_context_id: self.id,
      oldest_active_root_transaction_id: oldest,
      last_issued_transaction_id: state.transactions.last_issued_transaction_id(),
      active_root_transaction_ids,
    };
    state.snapshots.insert(id, snapshot);
    Ok(id)
  }

  /// Возвращает копию полей открытого снимка этой операционной.
  pub async fn snapshot(&self, id: SnapshotId) -> io::Result<Snapshot> {
    let state: async_lock::MutexGuard<'_, DatabaseState> = self.database.state.lock().await;
    Ok(self.get_snapshot(&state, id)?.clone())
  }

  /// Закрывает снимок и освобождает его ссылки на транзакции.
  pub async fn close_snapshot(&mut self, id: SnapshotId) -> io::Result<()> {
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = self.database.state.lock().await;
    self.get_snapshot(&state, id)?;
    state.snapshots.remove(&id);
    Ok(())
  }

  /// Читает тело версии, видимой указанному снимку.
  pub async fn read_row(&self, snapshot: SnapshotId, address: RowVersionRef) -> io::Result<Option<Vec<u8>>> {
    let state: async_lock::MutexGuard<'_, DatabaseState> = self.database.state.lock().await;
    let snapshot: &Snapshot = self.get_snapshot(&state, snapshot)?;
    let Some((header, body)): Option<(RowVersionHeader_DATA, Vec<u8>)> = table(&state, address.data_line_id)?.read_slot(address).await?
    else {
      return Ok(None);
    };
    Ok(
      visibility::visible(&state.transactions, snapshot, self.transaction_id(), header)
        .await?
        .then_some(body),
    )
  }

  /// Добавляет версию строки, лениво выдавая ID транзакции.
  pub async fn insert_row(&mut self, data_line_id: DataLineId, body: &[u8]) -> io::Result<RowVersionRef> {
    let database: Arc<OperationDatabase> = self.database.clone();
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = database.state.lock().await;
    self.check_active(&state)?;
    table(&state, data_line_id)?;
    self.rollback_only = true;
    let owner: TransactionShortId = self.issue(&mut state).await?;
    let address: RowVersionRef = table_mut(&mut state, data_line_id)?.append(owner, body).await?;
    self.rollback_only = false;
    Ok(address)
  }

  /// Добавляет новую версию и помечает прежнюю версию удалённой в текущей транзакции.
  pub async fn update_row(&mut self, snapshot: SnapshotId, address: RowVersionRef, body: &[u8]) -> io::Result<RowVersionRef> {
    let database: Arc<OperationDatabase> = self.database.clone();
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = database.state.lock().await;
    let mut header: RowVersionHeader_DATA = self.check_update(&state, snapshot, address).await?;
    self.rollback_only = true;
    let id: TransactionShortId = self.issue(&mut state).await?;
    let table: &mut PhysicalTable = table_mut(&mut state, address.data_line_id)?;
    let replacement: RowVersionRef = table.append(id, body).await?;
    header.invalidated_by_transaction_id = Some(id);
    table.write_header(address, header).await?;
    self.rollback_only = false;
    Ok(replacement)
  }

  /// Помечает видимую версию удалённой, сохраняя её адрес и тело.
  pub async fn delete_row(&mut self, snapshot: SnapshotId, address: RowVersionRef) -> io::Result<()> {
    let database: Arc<OperationDatabase> = self.database.clone();
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = database.state.lock().await;
    let mut header: RowVersionHeader_DATA = self.check_update(&state, snapshot, address).await?;
    self.rollback_only = true;
    header.invalidated_by_transaction_id = Some(self.issue(&mut state).await?);
    table_mut(&mut state, address.data_line_id)?.write_header(address, header).await?;
    self.rollback_only = false;
    Ok(())
  }

  /// Синхронизирует изменения перед публикацией фиксации корневой транзакции.
  pub async fn commit_transaction(&mut self) -> io::Result<()> {
    let database: Arc<OperationDatabase> = self.database.clone();
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = database.state.lock().await;
    self.check_active(&state)?;
    if self.scopes.iter().skip(1).any(|scope: &Scope| scope.savepoint.is_none()) {
      return Err(input("close nested transactions before committing"));
    }
    if let Some(root) = self.transaction_id() {
      self.rollback_only = true;
      for scope in self.scopes.iter().skip(1).rev() {
        if let Some(id) = scope.id {
          state.transactions.set_state_short(id, TransactionState::SubCommitted).await?;
        }
      }
      for table in state.tables.values_mut() {
        table.flush().await?;
      }
      state.transactions.set_state_short(root, TransactionState::Committed).await?;
      state.roots.remove(&root);
    }
    self.finish(&mut state);
    Ok(())
  }

  /// Отменяет корневую транзакцию и закрывает её снимки.
  pub async fn abort_transaction(&mut self) -> io::Result<()> {
    if self.scopes.is_empty() {
      return Err(input("no current transaction"));
    }
    let database: Arc<OperationDatabase> = self.database.clone();
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = database.state.lock().await;
    if let Some(root) = self.transaction_id()
      && state.roots.get(&root) == Some(&self.id)
    {
      self.rollback_only = true;
      state.transactions.set_state_short(root, TransactionState::Aborted).await?;
      state.roots.remove(&root);
    }
    self.finish(&mut state);
    Ok(())
  }

  /// Открывает логическую подтранзакцию без выдачи ID.
  pub async fn begin_subtransaction(&mut self) -> io::Result<()> {
    self.push_scope(None).await
  }

  /// Условно фиксирует открытую подтранзакцию.
  pub async fn commit_subtransaction(&mut self) -> io::Result<()> {
    self.finish_subtransaction(TransactionState::SubCommitted).await
  }

  /// Отменяет открытую подтранзакцию.
  pub async fn abort_subtransaction(&mut self) -> io::Result<()> {
    self.finish_subtransaction(TransactionState::Aborted).await
  }

  /// Создаёт именованную область отката.
  pub async fn savepoint(&mut self, name: impl Into<String>) -> io::Result<()> {
    let name: String = name.into();
    if name.is_empty() {
      return Err(input("savepoint name is empty"));
    }
    self.push_scope(Some(name)).await
  }

  /// Отменяет область заданной точки и все последующие области, оставляя точку доступной.
  pub async fn rollback_to_savepoint(&mut self, name: &str) -> io::Result<()> {
    let database: Arc<OperationDatabase> = self.database.clone();
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = database.state.lock().await;
    self.check_active(&state)?;
    let index: usize = self
      .scopes
      .iter()
      .rposition(|scope: &Scope| scope.savepoint.as_deref() == Some(name))
      .ok_or_else(|| input("unknown savepoint"))?;
    self.rollback_only = true;
    for scope in self.scopes[index..].iter().rev() {
      if let Some(id) = scope.id {
        state.transactions.set_state_short(id, TransactionState::Aborted).await?;
      }
    }
    self.scopes.truncate(index + 1);
    self.scopes[index].id = None;
    self.rollback_only = false;
    Ok(())
  }

  pub(crate) async fn close(&mut self) -> io::Result<()> {
    if !self.scopes.is_empty() {
      self.abort_transaction().await?;
    }
    self.closed = true;
    Ok(())
  }

  async fn push_scope(&mut self, savepoint: Option<String>) -> io::Result<()> {
    let state: async_lock::MutexGuard<'_, DatabaseState> = self.database.state.lock().await;
    self.check_active(&state)?;
    self.scopes.push(Scope { id: None, savepoint });
    Ok(())
  }

  async fn finish_subtransaction(&mut self, result: TransactionState) -> io::Result<()> {
    let database: Arc<OperationDatabase> = self.database.clone();
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = database.state.lock().await;
    self.check_active(&state)?;
    if self.scopes.len() < 2 || self.scopes.last().is_some_and(|scope: &Scope| scope.savepoint.is_some()) {
      return Err(input("no open subtransaction at the top of the scope stack"));
    }
    self.rollback_only = true;
    if let Some(id) = self.scopes.last().and_then(|scope: &Scope| scope.id) {
      state.transactions.set_state_short(id, result).await?;
    }
    self.scopes.pop();
    self.rollback_only = false;
    Ok(())
  }

  async fn issue(&mut self, state: &mut DatabaseState) -> io::Result<TransactionShortId> {
    let mut parent: Option<TransactionShortId> = None;
    for scope in &mut self.scopes {
      let id: TransactionShortId = if let Some(id) = scope.id {
        id
      } else {
        let id: TransactionShortId = state.transactions.begin_short(parent).await?;
        scope.id = Some(id);
        if parent.is_none() {
          state.roots.insert(id, self.id);
        }
        id
      };
      parent = Some(id);
    }
    parent.ok_or_else(|| input("no current transaction"))
  }

  fn check_active(&self, state: &DatabaseState) -> io::Result<()> {
    if self.closed
      || self.scopes.is_empty()
      || self.rollback_only
      || state.revoked.contains(&self.id)
      || self
        .transaction_id()
        .is_some_and(|id: TransactionShortId| state.roots.get(&id) != Some(&self.id))
    {
      return Err(input("no usable transaction in operation context"));
    }
    Ok(())
  }

  fn get_snapshot<'a>(&self, state: &'a DatabaseState, id: SnapshotId) -> io::Result<&'a Snapshot> {
    self.check_active(state)?;
    state
      .snapshots
      .get(&id)
      .filter(|snapshot: &&Snapshot| snapshot.owner_context_id == self.id)
      .ok_or_else(|| input("snapshot is closed or belongs to another context"))
  }

  async fn check_update(&self, state: &DatabaseState, snapshot: SnapshotId, address: RowVersionRef) -> io::Result<RowVersionHeader_DATA> {
    let snapshot: &Snapshot = self.get_snapshot(state, snapshot)?;
    let (header, _): (RowVersionHeader_DATA, Vec<u8>) = table(state, address.data_line_id)?.read(address).await?;
    if !visibility::visible(&state.transactions, snapshot, self.transaction_id(), header).await? {
      return Err(input("row version is not visible"));
    }
    if let Some(id) = header.invalidated_by_transaction_id {
      let outcome: Outcome = visibility::outcome(&state.transactions, id).await?;
      if outcome.state != TransactionState::Aborted {
        return Err(io::Error::new(io::ErrorKind::WouldBlock, "row version already modified"));
      }
    }
    Ok(header)
  }

  fn finish(&mut self, state: &mut DatabaseState) {
    state.revoked.remove(&self.id);
    state
      .snapshots
      .retain(|_: &SnapshotId, snapshot: &mut Snapshot| snapshot.owner_context_id != self.id);
    self.scopes.clear();
    self.rollback_only = false;
  }
}

fn table(state: &DatabaseState, id: DataLineId) -> io::Result<&PhysicalTable> {
  state.tables.get(&id).ok_or_else(|| input("unknown table"))
}

fn table_mut(state: &mut DatabaseState, id: DataLineId) -> io::Result<&mut PhysicalTable> {
  state.tables.get_mut(&id).ok_or_else(|| input("unknown table"))
}

fn input(message: &'static str) -> io::Error {
  io::Error::new(io::ErrorKind::InvalidInput, message)
}
