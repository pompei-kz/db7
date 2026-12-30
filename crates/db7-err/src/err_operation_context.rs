//! Ошибки компонентов operation-context с параметрами.

use std::io;

use crate::{ErrorCode, ErrorParameter, PlaceId, err_invalid_input, err_new, err_other, with_parameters};

/// Формирует ошибку `TableIsAlreadyRegistered` с контекстными параметрами.
pub fn err_table_is_already_registered(place_id: PlaceId, table_id: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::TableIsAlreadyRegistered, io::ErrorKind::AlreadyExists, "table is already registered"),
    [ErrorParameter::Unsigned { name: "table_id", value: table_id }],
  )
}

/// Формирует ошибку `TableUsesAnotherSegmentCache` с контекстными параметрами.
pub fn err_table_uses_another_segment_cache(place_id: PlaceId, table_id: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::TableUsesAnotherSegmentCache, io::ErrorKind::InvalidInput, "table uses another segment cache"),
    [ErrorParameter::Unsigned { name: "table_id", value: table_id }],
  )
}

/// Формирует ошибку `TableHasNoRowVersionHeaders` с контекстными параметрами.
pub fn err_table_has_no_row_version_headers(place_id: PlaceId, table_id: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::TableHasNoRowVersionHeaders, io::ErrorKind::InvalidInput, "table has no row version headers"),
    [ErrorParameter::Unsigned { name: "table_id", value: table_id }],
  )
}

/// Формирует ошибку `UnknownTable` с контекстными параметрами.
pub fn err_unknown_table(place_id: PlaceId, table_id: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::UnknownTable, "unknown table"),
    [ErrorParameter::Unsigned { name: "table_id", value: table_id }],
  )
}

/// Формирует ошибку `UnknownTable` с контекстными параметрами.
pub fn err_unknown_table_2(place_id: PlaceId, table_id: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::UnknownTable, "unknown table"),
    [ErrorParameter::Unsigned { name: "table_id", value: table_id }],
  )
}

/// Формирует ошибку `RowVersionAlreadyModified` с контекстными параметрами.
pub fn err_row_version_already_modified(place_id: PlaceId, conflicting_transaction_id: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::RowVersionAlreadyModified, io::ErrorKind::WouldBlock, "row version already modified"),
    [ErrorParameter::Unsigned { name: "conflicting_transaction_id", value: conflicting_transaction_id }],
  )
}

/// Формирует ошибку `SnapshotIsClosedOrBelongsToAnotherContext` с контекстными параметрами.
pub fn err_snapshot_is_closed_or_belongs_to_another_context(place_id: PlaceId, snapshot_id: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::SnapshotIsClosedOrBelongsToAnotherContext, "snapshot is closed or belongs to another context"),
    [ErrorParameter::Unsigned { name: "snapshot_id", value: snapshot_id }],
  )
}

/// Формирует ошибку `NoUsableTransactionInOperationContext` с контекстными параметрами.
pub fn err_no_usable_transaction_in_operation_context(place_id: PlaceId, revoked: bool) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::NoUsableTransactionInOperationContext, "no usable transaction in operation context"),
    [ErrorParameter::Boolean { name: "revoked", value: revoked }],
  )
}

/// Формирует ошибку `NoOpenSubtransactionAtTopOfScopeStack` с контекстными параметрами.
pub fn err_no_open_subtransaction_at_top_of_scope_stack(place_id: PlaceId, requested_state: String) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::NoOpenSubtransactionAtTopOfScopeStack, "no open subtransaction at the top of the scope stack"),
    [ErrorParameter::Text { name: "requested_state", value: requested_state }],
  )
}

/// Формирует ошибку `UnknownSavepoint` с контекстными параметрами.
pub fn err_unknown_savepoint(place_id: PlaceId, savepoint: String) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::UnknownSavepoint, "unknown savepoint"),
    [ErrorParameter::Text { name: "savepoint", value: savepoint }],
  )
}

/// Формирует ошибку `SavepointNameIsEmpty` с контекстными параметрами.
pub fn err_savepoint_name_is_empty(place_id: PlaceId, savepoint: String) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::SavepointNameIsEmpty, "savepoint name is empty"),
    [ErrorParameter::Text { name: "savepoint", value: savepoint }],
  )
}

/// Формирует ошибку `SnapshotIdExhausted` с контекстными параметрами.
pub fn err_snapshot_id_exhausted(place_id: PlaceId, snapshot_id: u64) -> io::Error {
  //
  with_parameters(
    err_other(place_id, ErrorCode::SnapshotIdExhausted, "snapshot ID exhausted"),
    [ErrorParameter::Unsigned { name: "snapshot_id", value: snapshot_id }],
  )
}

/// Формирует ошибку `ConditionallyCommittedTransactionHasNoParent` с контекстными параметрами.
pub fn err_conditionally_committed_transaction_has_no_parent(place_id: PlaceId, transaction_id: u64) -> io::Error {
  //
  with_parameters(
    err_new(
      place_id,
      ErrorCode::ConditionallyCommittedTransactionHasNoParent,
      io::ErrorKind::InvalidData,
      "conditionally committed transaction has no parent",
    ),
    [ErrorParameter::Unsigned { name: "transaction_id", value: transaction_id }],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_manager_context_id_database_root(
  place_id: crate::PlaceId,
  source: io::Error,
  operation: &str,
  context_id: u64,
  database_root: std::path::PathBuf,
) -> io::Error {
  //
  crate::with_parameters(
    crate::err_with_operation(place_id, source, operation),
    [
      ErrorParameter::Unsigned { name: "context_id", value: context_id },
      ErrorParameter::Path { name: "database_root", value: database_root },
    ],
  )
}

/// Формирует ошибку `TransactionIdsStillReferencedByRowVersions`.
pub fn err_transaction_ids_still_referenced_by_row_versions(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_other(
    place_id,
    crate::ErrorCode::TransactionIdsStillReferencedByRowVersions,
    "transaction IDs still referenced by row versions",
  )
}

/// Формирует ошибку `TransactionRolloverRequiresACompleteCatalog`.
pub fn err_transaction_rollover_requires_a_complete_catalog(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_other(
    place_id,
    crate::ErrorCode::TransactionRolloverRequiresACompleteCatalog,
    "transaction rollover requires a complete catalog",
  )
}

/// Формирует ошибку `RowVersionIsNotVisible`.
pub fn err_row_version_is_not_visible(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_invalid_input(place_id, crate::ErrorCode::RowVersionIsNotVisible, "row version is not visible")
}

/// Формирует ошибку `NoCurrentTransaction`.
pub fn err_no_current_transaction(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_invalid_input(place_id, crate::ErrorCode::NoCurrentTransaction, "no current transaction")
}

/// Формирует ошибку `NoCurrentTransaction`.
pub fn err_no_current_transaction_2(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_invalid_input(place_id, crate::ErrorCode::NoCurrentTransaction, "no current transaction")
}

/// Формирует ошибку `CloseNestedTransactionsBeforeCommitting`.
pub fn err_close_nested_transactions_before_committing(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_invalid_input(
    place_id,
    crate::ErrorCode::CloseNestedTransactionsBeforeCommitting,
    "close nested transactions before committing",
  )
}

/// Формирует ошибку `OperationContextClosedOrAlreadyHasTransaction`.
pub fn err_operation_context_closed_or_already_has_transaction(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_invalid_input(
    place_id,
    crate::ErrorCode::OperationContextClosedOrAlreadyHasTransaction,
    "operation context is closed or already has a transaction",
  )
}
