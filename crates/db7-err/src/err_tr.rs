//! Ошибки компонентов tr с параметрами.

use std::io;

use crate::{ErrorCode, ErrorParameter, PlaceId, err_invalid_data, err_invalid_input, err_new, err_other, with_parameters};

/// Формирует ошибку `InvalidTransactionSegmentGeometry` с контекстными параметрами.
pub fn err_invalid_tr_segment(place_id: PlaceId, segment_size: u64, segments_per_file: u64, memory_limit: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::InvalidTransactionSegmentGeometry, io::ErrorKind::InvalidInput, "invalid transaction segment geometry"),
    [
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
      ErrorParameter::Unsigned { name: "segments_per_file", value: segments_per_file },
      ErrorParameter::Unsigned { name: "memory_limit", value: memory_limit },
    ],
  )
}

/// Формирует ошибку `TransactionIdOutsideRolloverZones` с контекстными параметрами.
pub fn err_transaction_id_outside_rollover_zones(place_id: PlaceId, transaction_id: u64, other_transaction_id: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::TransactionIdOutsideRolloverZones, io::ErrorKind::InvalidData, "transaction ID outside rollover zones"),
    [
      ErrorParameter::Unsigned { name: "transaction_id", value: transaction_id },
      ErrorParameter::Unsigned { name: "other_transaction_id", value: other_transaction_id },
    ],
  )
}

/// Формирует ошибку `TransactionMetadataGenerationExhausted` с контекстными параметрами.
pub fn err_transaction_metadata_generation_exhausted(place_id: PlaceId, generation: u64) -> io::Error {
  //
  with_parameters(
    err_other(place_id, ErrorCode::TransactionMetadataGenerationExhausted, "transaction metadata generation exhausted"),
    [ErrorParameter::Unsigned { name: "generation", value: generation }],
  )
}

/// Формирует ошибку `MissingEarlierTransactionSegmentsInFile` с контекстными параметрами.
pub fn err_missing_earlier_transaction_segments_in_file(
  place_id: PlaceId,
  path: std::path::PathBuf,
  actual_size: u64,
  required_size: u64,
) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::MissingEarlierTransactionSegmentsInFile, "missing earlier transaction segments in file"),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Unsigned { name: "actual_size", value: actual_size },
      ErrorParameter::Unsigned { name: "required_size", value: required_size },
    ],
  )
}

/// Формирует ошибку `TransactionSegmentOffsetOverflow` с контекстными параметрами.
pub fn err_tr_offset_overflow(
  place_id: PlaceId,
  segment_set: String,
  byte_index: u64,
  segment_index: u64,
  file_index: u64,
  offset: u64,
  segment_size: u64,
) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::TransactionSegmentOffsetOverflow, "transaction segment offset overflow"),
    [
      ErrorParameter::Text { name: "segment_set", value: segment_set },
      ErrorParameter::Unsigned { name: "byte_index", value: byte_index },
      ErrorParameter::Unsigned { name: "segment_index", value: segment_index },
      ErrorParameter::Unsigned { name: "file_index", value: file_index },
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
    ],
  )
}

/// Формирует ошибку `TransactionIdIsNotIssuedInTheCurrentEpoch` с контекстными параметрами.
pub fn err_wrong_tr_epoch(place_id: PlaceId, transaction_id: u64, epoch: u64, current_epoch: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::TransactionIdIsNotIssuedInTheCurrentEpoch, "transaction ID is not issued in the current epoch"),
    [
      ErrorParameter::Unsigned { name: "transaction_id", value: transaction_id },
      ErrorParameter::Unsigned { name: "epoch", value: epoch },
      ErrorParameter::Unsigned { name: "current_epoch", value: current_epoch },
    ],
  )
}

/// Формирует ошибку `PreviousEpochIsStillInUse` с контекстными параметрами.
pub fn err_previous_epoch_is_still_in_use(place_id: PlaceId, confirmed: bool) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::PreviousEpochIsStillInUse, "previous epoch is still in use"),
    [ErrorParameter::Boolean { name: "confirmed", value: confirmed }],
  )
}

/// Формирует ошибку `TransactionRolloverIsBlocked` с контекстными параметрами.
pub fn err_transaction_rollover_is_blocked(place_id: PlaceId, confirmed: bool) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::TransactionRolloverIsBlocked, "transaction rollover is blocked"),
    [ErrorParameter::Boolean { name: "confirmed", value: confirmed }],
  )
}

/// Формирует ошибку `InvalidTransactionStateTransition` с контекстными параметрами.
pub fn err_invalid_tr_transition(
  place_id: PlaceId,
  transaction_id: u64,
  transaction_epoch: u64,
  current_state: String,
  target_state: String,
) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::InvalidTransactionStateTransition, "invalid transaction state transition"),
    [
      ErrorParameter::Unsigned { name: "transaction_id", value: transaction_id },
      ErrorParameter::Unsigned { name: "transaction_epoch", value: transaction_epoch },
      ErrorParameter::Text { name: "current_state", value: current_state },
      ErrorParameter::Text { name: "target_state", value: target_state },
    ],
  )
}

/// Формирует ошибку `InvalidParentTransactionId` с контекстными параметрами.
pub fn err_invalid_parent_transaction_id(place_id: PlaceId, parent_id: u64, transaction_id: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidParentTransactionId, "invalid parent transaction ID"),
    [
      ErrorParameter::Unsigned { name: "parent_id", value: parent_id },
      ErrorParameter::Unsigned { name: "transaction_id", value: transaction_id },
    ],
  )
}

/// Формирует ошибку `PreviousEpochMustBeRetiredBeforeIssuingMiddleZoneIds` с контекстными параметрами.
pub fn err_previous_epoch_must_be_retired_before_issuing_middle_zone_ids(place_id: PlaceId, transaction_id: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(
      place_id,
      ErrorCode::PreviousEpochMustBeRetiredBeforeIssuingMiddleZoneIds,
      "previous epoch must be retired before issuing middle-zone IDs",
    ),
    [ErrorParameter::Unsigned { name: "transaction_id", value: transaction_id }],
  )
}

/// Формирует ошибку `NoValidTransactionCursorInDatabaseMetadata` с контекстными параметрами.
pub fn err_no_valid_transaction_cursor_in_database_metadata(place_id: PlaceId, path: std::path::PathBuf) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::NoValidTransactionCursorInDatabaseMetadata, "no valid transaction cursor in database metadata"),
    [ErrorParameter::Path { name: "path", value: path }],
  )
}

/// Формирует ошибку `TransactionCursorAlreadyExists` с контекстными параметрами.
pub fn err_transaction_cursor_already_exists(place_id: PlaceId, path: std::path::PathBuf) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::TransactionCursorAlreadyExists, "transaction cursor already exists"),
    [ErrorParameter::Path { name: "path", value: path }],
  )
}

/// Формирует ошибку `TransactionSegmentFilesAlreadyExist` с контекстными параметрами.
pub fn err_transaction_segment_files_already_exist(place_id: PlaceId, path: std::path::PathBuf) -> io::Error {
  //
  with_parameters(
    err_new(
      place_id,
      ErrorCode::TransactionSegmentFilesAlreadyExist,
      io::ErrorKind::AlreadyExists,
      "transaction segment files already exist",
    ),
    [ErrorParameter::Path { name: "path", value: path }],
  )
}

/// Формирует ошибку `NoValidTransactionMetadataCopy` с контекстными параметрами.
pub fn err_no_valid_transaction_metadata_copy(place_id: PlaceId, copies_checked: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::NoValidTransactionMetadataCopy, io::ErrorKind::InvalidData, "no valid transaction metadata copy"),
    [ErrorParameter::Unsigned { name: "copies_checked", value: copies_checked }],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_transaction_store_length(place_id: crate::PlaceId, source: io::Error, path: &std::path::Path, length: u64) -> io::Error {
  //
  crate::with_parameters(crate::err_with_path(place_id, source, path), [ErrorParameter::Unsigned { name: "length", value: length }])
}

/// Формирует ошибку с параметрами операции.
pub fn err_transaction_meta_slot_offset(place_id: crate::PlaceId, source: io::Error, slot: u64, offset: u64) -> io::Error {
  //
  crate::with_parameters(
    crate::err_with_place(place_id, source),
    [
      ErrorParameter::Unsigned { name: "slot", value: slot },
      ErrorParameter::Unsigned { name: "offset", value: offset },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_transaction_meta_generation_epoch(place_id: crate::PlaceId, source: io::Error, generation: u64, epoch: u64) -> io::Error {
  //
  crate::with_parameters(
    crate::err_with_place(place_id, source),
    [
      ErrorParameter::Unsigned { name: "generation", value: generation },
      ErrorParameter::Unsigned { name: "epoch", value: epoch },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_tr_meta_write(place_id: crate::PlaceId, source: io::Error, generation: u64, offset: u64, epoch: u64) -> io::Error {
  //
  crate::with_parameters(
    crate::err_with_place(place_id, source),
    [
      ErrorParameter::Unsigned { name: "generation", value: generation },
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "epoch", value: epoch },
    ],
  )
}

/// Формирует ошибку `TransactionStoreMustBeReopenedAfterAnInterruptedUpdate`.
pub fn err_transaction_store_must_be_reopened_after_an_interrupted_update(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_other(
    place_id,
    crate::ErrorCode::TransactionStoreMustBeReopenedAfterAnInterruptedUpdate,
    "transaction store must be reopened after an interrupted update",
  )
}

/// Формирует ошибку `TransactionEpochExhausted`.
pub fn err_transaction_epoch_exhausted(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_other(place_id, crate::ErrorCode::TransactionEpochExhausted, "transaction epoch exhausted")
}

/// Формирует ошибку `PreviousTransactionIdsAreStillInUse`.
pub fn err_previous_transaction_ids_are_still_in_use(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_other(place_id, crate::ErrorCode::PreviousTransactionIdsAreStillInUse, "previous transaction IDs are still in use")
}

/// Формирует ошибку `TransactionEpochExhausted`.
pub fn err_transaction_epoch_exhausted_2(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_other(place_id, crate::ErrorCode::TransactionEpochExhausted, "transaction epoch exhausted")
}

/// Формирует ошибку `CurrentTransactionEpochIsNotExhausted`.
pub fn err_current_transaction_epoch_is_not_exhausted(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_invalid_input(place_id, crate::ErrorCode::CurrentTransactionEpochIsNotExhausted, "current transaction epoch is not exhausted")
}

/// Формирует ошибку `TransactionIdEpochExhausted`.
pub fn err_transaction_id_epoch_exhausted(place_id: crate::PlaceId) -> std::io::Error {
  //
  crate::err_other(place_id, crate::ErrorCode::TransactionIdEpochExhausted, "transaction ID epoch exhausted")
}
