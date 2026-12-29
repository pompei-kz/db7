//! Правила видимости версии в снимке.
//!
//! Проверяет создание и удаление отдельно, включая замороженные ссылки и исходы вложенных транзакций.

use db7_err::p;

use std::{cmp::Ordering, io};

use db7_storage::RowVersionHeader_DATA;
use db7_tr::{TransactionShortId, TransactionState, TransactionStore};

use crate::Snapshot;

/// Итог изменения с учётом цепочки родителей.
#[rustfmt::skip]
pub(crate) struct Outcome {

  /// Корневая транзакция.
  pub(crate) root: TransactionShortId,

  /// Состояние ветви. Условная фиксация разрешается через предков.
  pub(crate) state: TransactionState,
}

pub(crate) async fn outcome(store: &TransactionStore, mut id: TransactionShortId) -> io::Result<Outcome> {
  let mut state: TransactionState = TransactionState::Committed;
  loop {
    let current: TransactionState = store.state_short(id)
                                         .await?;
    match current {
      TransactionState::Aborted => state = TransactionState::Aborted,
      TransactionState::InProgress if state != TransactionState::Aborted => state = TransactionState::InProgress,
      _ => (),
    }
    let Some(parent): Option<TransactionShortId> = store.parent_short(id)
                                                        .await?
    else {
      if current == TransactionState::SubCommitted {
        return Err(db7_err::with_parameter(db7_err::new(p!(gAI7Y7M9KP),
                                                        db7_err::ErrorCode::ConditionallyCommittedTransactionHasNoParent,
                                                        io::ErrorKind::InvalidData,
                                                        "conditionally committed transaction has no parent"),
                                           db7_err::ErrorParameter::Unsigned { name: "transaction_id",
                                                                               value: id.get()
                                                                                        .into() }));
      }
      return Ok(Outcome { root: id, state });
    };
    id = parent;
  }
}

pub(crate) async fn change_visible(store: &TransactionStore,
                                   snapshot: &Snapshot,
                                   own_root: Option<TransactionShortId>,
                                   id: TransactionShortId)
                                   -> io::Result<bool> {
  let result: Outcome = outcome(store, id).await?;
  if own_root == Some(result.root) {
    return Ok(result.state != TransactionState::Aborted);
  }
  let Some(last): Option<TransactionShortId> = snapshot.last_issued_transaction_id else {
    return Ok(false);
  };
  Ok(id.compare(last, store.overlapping())? != Ordering::Greater
     && !snapshot.active_root_transaction_ids
                 .contains(&result.root)
     && result.state == TransactionState::Committed)
}

pub(crate) async fn visible(store: &TransactionStore,
                            snapshot: &Snapshot,
                            own_root: Option<TransactionShortId>,
                            header: RowVersionHeader_DATA)
                            -> io::Result<bool> {
  if !header.flags
            .created_by_transaction_id_frozen()
     && !change_visible(store, snapshot, own_root, header.created_by_transaction_id).await?
  {
    return Ok(false);
  }
  match header.invalidated_by_transaction_id {
    None => Ok(true),
    Some(id) => Ok(!change_visible(store, snapshot, own_root, id).await?),
  }
}
