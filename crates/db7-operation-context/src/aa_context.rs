//! Общие идентификаторы и снимки операционной.
//!
//! Снимок фиксирует границу выдачи коротких ID и активные на эту границу корневые транзакции.

use std::{collections::BTreeSet, sync::Arc};

use db7_tr::TransactionShortId;

/// Идентификатор операционной в менеджере сервера.
pub type OperationContextId = u64;

/// Идентификатор зарегистрированного снимка БД.
pub type SnapshotId = u64;

/// Дескриптор операционной, которой владеет менеджер.
pub type OperationContextHandle = Arc<async_lock::Mutex<crate::OperationContext>>;

/// Монопольный доступ к операционной задачи.
pub type OperationContextGuard<'a> = async_lock::MutexGuard<'a, crate::OperationContext>;

/// Граница видимости чужих операций для одного снимка.
#[derive(Clone, Debug)]
#[rustfmt::skip]
pub struct Snapshot {

  /// Идентификатор зарегистрированного снимка.
  pub id: SnapshotId,

  /// Операционная, создавшая снимок.
  pub owner_context_id: OperationContextId,

  /// Самая старая активная корневая транзакция с учётом смены эпохи.
  pub oldest_active_root_transaction_id: Option<TransactionShortId>,

  /// Последний выданный на момент снимка ID.
  pub last_issued_transaction_id: Option<TransactionShortId>,

  /// Корневые транзакции, исход которых ещё не был опубликован.
  pub active_root_transaction_ids: BTreeSet<TransactionShortId>,
}
