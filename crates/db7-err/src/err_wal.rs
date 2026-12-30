//! Ошибки компонентов wal с параметрами.

use std::io;

use crate::{ErrorCode, ErrorParameter, PlaceId, err_invalid_data, err_new, err_other, with_parameters};

/// Формирует ошибку `UnknownWalRecordType` с контекстными параметрами.
pub fn err_unknown_wal_record_type(place_id: PlaceId, record_type: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::UnknownWalRecordType, "unknown WAL record type"),
    [ErrorParameter::Unsigned { name: "record_type", value: record_type }],
  )
}

/// Формирует ошибку `InvalidWalRecordLength` с контекстными параметрами.
pub fn err_invalid_wal_record_length(place_id: PlaceId, record_length: u64, segment_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidWalRecordLength, "invalid WAL record length"),
    [
      ErrorParameter::Unsigned { name: "record_length", value: record_length },
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
    ],
  )
}

/// Формирует ошибку `WalSegmentIndexOverflow` с контекстными параметрами.
pub fn err_wal_segment_index_overflow(
  place_id: PlaceId,
  segment_index: u64,
  offset: u64,
  advance_size: u64,
  segment_size: u64,
) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::WalSegmentIndexOverflow, "WAL segment index overflow"),
    [
      ErrorParameter::Unsigned { name: "segment_index", value: segment_index },
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "advance_size", value: advance_size },
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
    ],
  )
}

/// Формирует ошибку `InvalidWalSegmentGeometry` с контекстными параметрами.
pub fn err_invalid_wal_segment(place_id: PlaceId, segment_size: u64, segments_per_file: u64, memory_limit: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::InvalidWalSegmentGeometry, io::ErrorKind::InvalidInput, "invalid WAL segment geometry"),
    [
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
      ErrorParameter::Unsigned { name: "segments_per_file", value: segments_per_file },
      ErrorParameter::Unsigned { name: "memory_limit", value: memory_limit },
    ],
  )
}

/// Формирует ошибку `NoValidWalMetadataCopy` с контекстными параметрами.
pub fn err_no_valid_wal_metadata_copy(place_id: PlaceId, copies_checked: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::NoValidWalMetadataCopy, "no valid WAL metadata copy"),
    [ErrorParameter::Unsigned { name: "copies_checked", value: copies_checked }],
  )
}

/// Формирует ошибку `WalMetadataGenerationExhausted` с контекстными параметрами.
pub fn err_wal_metadata_generation_exhausted(place_id: PlaceId, generation: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::WalMetadataGenerationExhausted, "WAL metadata generation exhausted"),
    [ErrorParameter::Unsigned { name: "generation", value: generation }],
  )
}

/// Формирует ошибку `MissingWalSegmentBeforeAppendPosition` с контекстными параметрами.
pub fn err_missing_wal_segment_before_append_position(
  place_id: PlaceId,
  path: std::path::PathBuf,
  actual_size: u64,
  segment_offset: u64,
  confirmed_bytes: u64,
) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::MissingWalSegmentBeforeAppendPosition, "missing WAL segment before append position"),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Unsigned { name: "actual_size", value: actual_size },
      ErrorParameter::Unsigned { name: "segment_offset", value: segment_offset },
      ErrorParameter::Unsigned { name: "confirmed_bytes", value: confirmed_bytes },
    ],
  )
}

/// Формирует ошибку `WalMustBeReopenedAfterAnInterruptedUpdate` с контекстными параметрами.
pub fn err_wal_needs_reopen(place_id: PlaceId, path: std::path::PathBuf) -> io::Error {
  //
  with_parameters(
    err_other(place_id, ErrorCode::WalMustBeReopenedAfterAnInterruptedUpdate, "WAL must be reopened after an interrupted update"),
    [ErrorParameter::Path { name: "path", value: path }],
  )
}

/// Формирует ошибку `WalRecordReferenceOutsideConfirmedRange` с контекстными параметрами.
pub fn err_wal_reference_out_of_range(place_id: PlaceId, segment_index: u64, offset: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::WalRecordReferenceOutsideConfirmedRange, "WAL record reference is outside the confirmed range"),
    [
      ErrorParameter::Unsigned { name: "segment_index", value: segment_index },
      ErrorParameter::Unsigned { name: "offset", value: offset },
    ],
  )
}

/// Формирует ошибку `WalRecordExceedsSegmentSize` с контекстными параметрами.
pub fn err_wal_record_exceeds_segment_size(place_id: PlaceId, payload_size: u64, header_size: u64, segment_size: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::WalRecordExceedsSegmentSize, io::ErrorKind::InvalidInput, "WAL record exceeds segment size"),
    [
      ErrorParameter::Unsigned { name: "payload_size", value: payload_size },
      ErrorParameter::Unsigned { name: "header_size", value: header_size },
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
    ],
  )
}

/// Формирует ошибку `WalSegmentFilesAlreadyExist` с контекстными параметрами.
pub fn err_wal_segment_files_already_exist(place_id: PlaceId, path: std::path::PathBuf) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::WalSegmentFilesAlreadyExist, io::ErrorKind::AlreadyExists, "WAL segment files already exist"),
    [ErrorParameter::Path { name: "path", value: path }],
  )
}

/// Преобразует ошибку записи копии метаданных WAL, добавляя поколение и смещение.
pub fn err_wal_metadata_write(place_id: PlaceId, error: io::Error, generation: u64, offset: u64) -> io::Error {
  //
  crate::with_parameters(
    crate::err_with_place(place_id, error),
    [
      ErrorParameter::Unsigned { name: "generation", value: generation },
      ErrorParameter::Unsigned { name: "offset", value: offset },
    ],
  )
}

/// Преобразует ошибку синхронизации метаданных WAL, добавляя поколение.
pub fn err_wal_metadata_sync(place_id: PlaceId, error: io::Error, generation: u64) -> io::Error {
  //
  crate::with_parameter(crate::err_with_place(place_id, error), ErrorParameter::Unsigned { name: "generation", value: generation })
}

/// Формирует ошибку с параметрами операции.
pub fn err_wal_meta_slot_offset(place_id: crate::PlaceId, source: io::Error, slot: u64, offset: u64) -> io::Error {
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
pub fn err_wal_length(place_id: crate::PlaceId, source: io::Error, path: &std::path::Path, length: u64) -> io::Error {
  //
  crate::with_parameters(crate::err_with_path(place_id, source, path), [ErrorParameter::Unsigned { name: "length", value: length }])
}

/// Формирует ошибку с параметрами операции.
pub fn err_wal_outside_database(
  place_id: crate::PlaceId,
  source: io::Error,
  path: std::path::PathBuf,
  database_root: std::path::PathBuf,
) -> io::Error {
  //
  crate::with_parameters(
    crate::err_reclassify(
      place_id,
      ErrorCode::WalDirectoryIsOutsideTheDatabase,
      io::ErrorKind::InvalidInput,
      "WAL directory is outside the database",
      source,
    ),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Path { name: "database_root", value: database_root },
    ],
  )
}

/// Формирует ошибку выхода записи WAL за подтверждённую границу.
pub fn err_wal_incomplete_record(
  place_id: PlaceId,
  position: (u64, u64),
  size_name: &'static str,
  size: u64,
  durable: (u64, u64),
) -> io::Error {
  //
  let (segment_index, record_offset): (u64, u64) = position;
  let (durable_segment_index, durable_offset): (u64, u64) = durable;
  with_parameters(
    err_invalid_data(place_id, ErrorCode::IncompleteWalRecordInConfirmedRange, "incomplete WAL record in confirmed range"),
    [
      ErrorParameter::Unsigned { name: "segment_index", value: segment_index },
      ErrorParameter::Unsigned { name: "record_offset", value: record_offset },
      ErrorParameter::Unsigned { name: size_name, value: size },
      ErrorParameter::Unsigned { name: "durable_segment_index", value: durable_segment_index },
      ErrorParameter::Unsigned { name: "durable_offset", value: durable_offset },
    ],
  )
}

/// Формирует ошибку переполнения смещения файла WAL.
pub fn err_wal_file_offset(
  place_id: PlaceId,
  segment_index: u64,
  record_offset: u64,
  file_index: u64,
  offset: u64,
  segment_size: u64,
) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::WalFileOffsetOverflow, "WAL file offset overflow"),
    [
      ErrorParameter::Unsigned { name: "segment_index", value: segment_index },
      ErrorParameter::Unsigned { name: "record_offset", value: record_offset },
      ErrorParameter::Unsigned { name: "file_index", value: file_index },
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
    ],
  )
}

/// Преобразует ошибку сброса метаданных БД при контрольной точке WAL.
pub fn err_wal_checkpoint_metadata(
  place_id: PlaceId,
  source: io::Error,
  segment_index: u64,
  record_offset: u64,
  database_root: std::path::PathBuf,
) -> io::Error {
  //
  with_parameters(
    crate::err_with_operation(place_id, source, "сброс метаданных БД"),
    [
      ErrorParameter::Unsigned { name: "segment_index", value: segment_index },
      ErrorParameter::Unsigned { name: "record_offset", value: record_offset },
      ErrorParameter::Path { name: "database_root", value: database_root },
    ],
  )
}

#[cfg(test)]
#[path = "err_wal_aatst.rs"]
mod tests;
