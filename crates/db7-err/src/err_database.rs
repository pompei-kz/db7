//! Ошибки компонентов database с параметрами.

use std::io;

use crate::{ErrorCode, ErrorParameter, PlaceId, err_invalid_data, err_new, with_parameters};

/// Формирует ошибку `InvalidDatabaseFilePrefix` с контекстными параметрами.
pub fn err_invalid_database_file_prefix(place_id: PlaceId, prefix: String) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::InvalidDatabaseFilePrefix, io::ErrorKind::InvalidInput, "invalid database file prefix"),
    [ErrorParameter::Text { name: "prefix", value: prefix }],
  )
}

/// Формирует ошибку `DatabaseFilePrefixesCollide` с контекстными параметрами.
pub fn err_database_file_prefixes_collide(place_id: PlaceId, transaction_prefix: String, wal_prefix: String) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::DatabaseFilePrefixesCollide, io::ErrorKind::InvalidInput, "database file prefixes collide"),
    [
      ErrorParameter::Text { name: "transaction_prefix", value: transaction_prefix },
      ErrorParameter::Text { name: "wal_prefix", value: wal_prefix },
    ],
  )
}

/// Формирует ошибку `MetadataPrefixExceeds15Utf8Bytes` с контекстными параметрами.
pub fn err_metadata_prefix_exceeds15_utf8_bytes(place_id: PlaceId, prefix: String) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::MetadataPrefixExceeds15Utf8Bytes, io::ErrorKind::InvalidInput, "metadata prefix exceeds 15 UTF-8 bytes"),
    [ErrorParameter::Text { name: "prefix", value: prefix }],
  )
}

/// Создаёт ошибку некорректных метаданных БД.
pub fn err_invalid_database_metadata(place_id: PlaceId) -> io::Error {
  //
  err_invalid_data(place_id, ErrorCode::InvalidDatabaseMetadata, "invalid database metadata")
}

/// Формирует ошибку с параметрами операции.
pub fn err_transaction_cursor_generation(place_id: crate::PlaceId, source: io::Error, generation: u64) -> io::Error {
  //
  crate::with_parameters(crate::err_with_place(place_id, source), [ErrorParameter::Unsigned { name: "generation", value: generation }])
}

/// Формирует ошибку с параметрами операции.
pub fn err_transaction_cursor_generation_offset(place_id: crate::PlaceId, source: io::Error, generation: u64, offset: u64) -> io::Error {
  //
  crate::with_parameters(
    crate::err_with_place(place_id, source),
    [
      ErrorParameter::Unsigned { name: "generation", value: generation },
      ErrorParameter::Unsigned { name: "offset", value: offset },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_transaction_cursor_slot_offset(place_id: crate::PlaceId, source: io::Error, slot: u64, offset: u64) -> io::Error {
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
pub fn err_invalid_database_metadata_2(place_id: crate::PlaceId, source: io::Error, path: std::path::PathBuf) -> io::Error {
  //
  crate::with_parameters(
    crate::err_reclassify(place_id, ErrorCode::InvalidDatabaseMetadata, io::ErrorKind::InvalidData, "invalid database metadata", source),
    [ErrorParameter::Path { name: "path", value: path }],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_database_meta_path(place_id: crate::PlaceId, path: std::path::PathBuf) -> io::Error {
  //
  crate::with_parameters(crate::err_invalid_database_metadata(place_id), [ErrorParameter::Path { name: "path", value: path }])
}

/// Формирует ошибку с параметрами операции.
pub fn err_database_meta_path_2(place_id: crate::PlaceId, path: std::path::PathBuf) -> io::Error {
  //
  crate::with_parameters(crate::err_invalid_database_metadata(place_id), [ErrorParameter::Path { name: "path", value: path }])
}
/// Формирует ошибку не абсолютного корня БД с исходным и полученным путями.
pub fn err_database_root_must_be_absolute(place_id: PlaceId, path: std::path::PathBuf, requested_path: std::path::PathBuf) -> io::Error {
  //
  crate::DbError::err_new(
    ErrorCode::DatabaseRootMustBeAbsolute,
    place_id,
    "database root must be absolute",
    vec![
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Path { name: "requested_path", value: requested_path },
    ],
  )
  .into_io(io::ErrorKind::InvalidInput)
}
