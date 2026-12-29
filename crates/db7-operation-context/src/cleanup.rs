//! Очистка ссылок перед повторной выдачей коротких ID.
//!
//! Замораживает подтверждённых создателей и удаляет ссылки, исход которых уже одинаков для всех снимков.

use db7_err::p;

use std::{collections::BTreeSet, io};

use db7_storage::{DataLineId, RowVersionHeader_DATA, RowVersionRef, SegmentIndex};
use db7_tr::{TransactionShortId, TransactionState, TransactionStore};

use crate::{
  OperationContextId, OperationDatabase, Snapshot, SnapshotId,
  manager::DatabaseState,
  visibility::{self, Outcome},
};

fn maintenance_error(error: io::Error,
                     database: &OperationDatabase,
                     state: &DatabaseState,
                     overlapping: bool,
                     next: Option<TransactionShortId>)
                     -> io::Error {
  let mut parameters: Vec<db7_err::ErrorParameter> = vec![db7_err::ErrorParameter::Path { name: "database_root",
                                                                                          value: database.database()
                                                                                                         .root()
                                                                                                         .to_path_buf() },
                                                          db7_err::ErrorParameter::Unsigned { name: "registered_tables",
                                                                                              value: state.tables
                                                                                                          .len()
                                                                                                     as u64 },
                                                          db7_err::ErrorParameter::Boolean { name: "overlapping", value: overlapping },];
  if let Some(id) = next {
    parameters.push(db7_err::ErrorParameter::Unsigned { name: "next_transaction_id",
                                                        value: id.get()
                                                                 .into() });
  }
  db7_err::with_parameters(error, parameters)
}

impl OperationDatabase {
  /// Освобождает устаревшие ссылки и при достижении границы переводит БД в следующий режим выдачи.
  /// Перед сменой режима `confirm_complete_catalog` проверяет, что открыты все таблицы с версиями
  /// и вне реестра БД отсутствуют потребители коротких ID. Вызывается под барьером изменений.
  /// Возвращает ошибку, если переход пока заблокирован.
  pub async fn maintain_transaction_ids(&self, confirm_complete_catalog: impl FnOnce(&[DataLineId]) -> io::Result<bool>) -> io::Result<()> {
    let mut state: async_lock::MutexGuard<'_, DatabaseState> = self.state
                                                                   .lock()
                                                                   .await;
    let overlapping: bool = state.transactions
                                 .overlapping();
    let next: Option<TransactionShortId> = state.transactions
                                                .next_short_id();
    let boundary: bool = if overlapping {
      next.is_none_or(|id: TransactionShortId| !id.is_low())
    } else {
      next.is_none()
    };
    if !boundary && !overlapping && next.is_some_and(|id: TransactionShortId| !id.is_high()) {
      return Ok(());
    }
    if boundary {
      let registered: Vec<DataLineId> = state.tables
                                             .keys()
                                             .copied()
                                             .collect();
      if !confirm_complete_catalog(&registered).map_err(|error: io::Error| {
                                                 maintenance_error(db7_err::with_operation(p!(Z7h43WksuC),
                                                                                           error,
                                                                                           "проверка полноты каталога"),
                                                                   self,
                                                                   &state,
                                                                   overlapping,
                                                                   next)
                                               })?
      {
        return Err(maintenance_error(db7_err::other(p!(VJrdx5n0rI),
                                                    db7_err::ErrorCode::TransactionRolloverRequiresACompleteCatalog,
                                                    "transaction rollover requires a complete catalog"),
                                     self,
                                     &state,
                                     overlapping,
                                     next));
      }
      abort_blocking_contexts(&mut state, overlapping).await?;
    }

    let blocked: bool = clean_tables(&mut state, overlapping).await?;
    if boundary {
      if blocked {
        return Err(maintenance_error(db7_err::other(p!(V60ZkHBFLY),
                                                    db7_err::ErrorCode::TransactionIdsStillReferencedByRowVersions,
                                                    "transaction IDs still referenced by row versions"),
                                     self,
                                     &state,
                                     overlapping,
                                     next));
      }
      if overlapping {
        state.transactions
             .end_overlap(true)
             .await?;
      } else {
        state.transactions
             .begin_overlap(true)
             .await?;
      }
    }
    Ok(())
  }
}

fn needs_retirement(id: TransactionShortId, overlapping: bool) -> bool {
  if overlapping { id.is_high() } else { !id.is_high() }
}

async fn abort_blocking_contexts(state: &mut DatabaseState, overlapping: bool) -> io::Result<()> {
  let mut owners: BTreeSet<OperationContextId> =
    state.roots
         .iter()
         .filter(|(id, _): &(&TransactionShortId, &OperationContextId)| needs_retirement(**id, overlapping))
         .map(|(_, owner): (&TransactionShortId, &OperationContextId)| *owner)
         .collect();
  for snapshot in state.snapshots
                       .values()
  {
    if snapshot.last_issued_transaction_id
               .is_none_or(|id: TransactionShortId| needs_retirement(id, overlapping))
       || snapshot.active_root_transaction_ids
                  .iter()
                  .any(|&id: &TransactionShortId| needs_retirement(id, overlapping))
    {
      owners.insert(snapshot.owner_context_id);
    }
  }
  let roots: Vec<TransactionShortId> = state.roots
                                            .iter()
                                            .filter(|(_, owner): &(&TransactionShortId, &OperationContextId)| owners.contains(owner))
                                            .map(|(&id, _): (&TransactionShortId, &OperationContextId)| id)
                                            .collect();

  for id in roots {
    state.transactions
         .set_state_short(id, TransactionState::Aborted)
         .await?;
    state.roots
         .remove(&id);
  }
  state.revoked
       .extend(owners.iter()
                     .copied());
  state.snapshots
       .retain(|_: &SnapshotId, snapshot: &mut Snapshot| !owners.contains(&snapshot.owner_context_id));
  Ok(())
}

async fn clean_tables(state: &mut DatabaseState, overlapping: bool) -> io::Result<bool> {
  let mut blocked: bool = false;
  for table in state.tables
                    .values_mut()
  {
    for index in 0..table.segment_count()? {
      let segment: SegmentIndex = SegmentIndex(index);
      for (tuple_index, slot) in table.headers(segment)
                                      .await?
                                      .into_iter()
                                      .enumerate()
      {
        let Some(original): Option<RowVersionHeader_DATA> = slot else {
          continue;
        };
        let address: RowVersionRef = RowVersionRef { data_line_id: table.id(), segment, tuple_index };
        let mut header: RowVersionHeader_DATA = original;
        let mut row_blocked: bool = false;
        let creator: TransactionShortId = header.created_by_transaction_id;
        if !header.flags
                  .created_by_transaction_id_frozen()
           && chain_needs_retirement(&state.transactions, creator, overlapping).await?
        {
          let result: Outcome = visibility::outcome(&state.transactions, creator).await?;
          match result.state {
            TransactionState::Aborted => {
              table.remove_version(address)
                   .await?;
              continue;
            }
            TransactionState::Committed
              if visible_to_all(&state.transactions,
                                state.snapshots
                                     .values(),
                                creator).await? =>
            {
              header.flags
                    .set_created_by_transaction_id_frozen(true);
            }
            _ => row_blocked = true,
          }
        }
        if let Some(deleter) = header.invalidated_by_transaction_id
           && chain_needs_retirement(&state.transactions, deleter, overlapping).await?
        {
          let result: Outcome = visibility::outcome(&state.transactions, deleter).await?;
          match result.state {
            TransactionState::Aborted => header.invalidated_by_transaction_id = None,
            TransactionState::Committed
              if visible_to_all(&state.transactions,
                                state.snapshots
                                     .values(),
                                deleter).await? =>
            {
              table.remove_version(address)
                   .await?;
              continue;
            }
            _ => row_blocked = true,
          }
        }
        blocked |= row_blocked;
        if header != original {
          table.write_header(address, header)
               .await?;
        }
      }
    }
    table.flush()
         .await?;
  }
  Ok(blocked)
}

async fn chain_needs_retirement(store: &TransactionStore, mut id: TransactionShortId, overlapping: bool) -> io::Result<bool> {
  loop {
    if needs_retirement(id, overlapping) {
      return Ok(true);
    }
    let Some(parent): Option<TransactionShortId> = store.parent_short(id)
                                                        .await?
    else {
      return Ok(false);
    };
    id = parent;
  }
}

async fn visible_to_all<'a>(store: &TransactionStore,
                            snapshots: impl Iterator<Item = &'a Snapshot>,
                            id: TransactionShortId)
                            -> io::Result<bool> {
  for snapshot in snapshots {
    if !visibility::change_visible(store, snapshot, None, id).await? {
      return Ok(false);
    }
  }
  Ok(true)
}
