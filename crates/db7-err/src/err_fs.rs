//! Ошибки компонента fs.

use std::io;

use crate::{ErrorCode, ErrorParameter};

/// Формирует ошибку с параметрами операции.
pub fn err_integer_conversion_failed(
  place_id: crate::PlaceId,
  source: impl Into<Box<dyn std::error::Error + Send + Sync>>,
  path: std::path::PathBuf,
  offset: u64,
  size: u64,
) -> io::Error {
  //
  crate::with_parameters(
    crate::err_new(place_id, ErrorCode::IntegerConversionFailed, io::ErrorKind::InvalidInput, source),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "size", value: size },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_integer_conversion_failed_2(
  place_id: crate::PlaceId,
  source: impl Into<Box<dyn std::error::Error + Send + Sync>>,
  path: std::path::PathBuf,
  offset: u64,
  size: u64,
) -> io::Error {
  //
  crate::with_parameters(
    crate::err_new(place_id, ErrorCode::IntegerConversionFailed, io::ErrorKind::UnexpectedEof, source),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "size", value: size },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_integer_conversion_failed_3(
  place_id: crate::PlaceId,
  source: impl Into<Box<dyn std::error::Error + Send + Sync>>,
  path: std::path::PathBuf,
  length: u64,
) -> io::Error {
  //
  crate::with_parameters(
    crate::err_new(place_id, ErrorCode::IntegerConversionFailed, io::ErrorKind::InvalidInput, source),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Unsigned { name: "length", value: length },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_memory_length(place_id: crate::PlaceId, source: io::Error, path: &std::path::Path, length: u64) -> io::Error {
  //
  crate::with_parameters(crate::err_with_path(place_id, source, path), [ErrorParameter::Unsigned { name: "length", value: length }])
}

/// Формирует ошибку с параметрами операции.
pub fn err_file_system_length(place_id: crate::PlaceId, source: io::Error, path: &std::path::Path, length: u64) -> io::Error {
  //
  crate::with_parameters(crate::err_with_path(place_id, source, path), [ErrorParameter::Unsigned { name: "length", value: length }])
}
