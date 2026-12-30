//! Ошибки компонентов segment-cache-mirror с параметрами.

use std::io;

use crate::{ErrorCode, ErrorParameter, PlaceId, err_new, with_parameters};

/// Формирует ошибку `SegmentExceedsCacheCapacity` с контекстными параметрами.
pub fn err_segment_exceeds_cache_capacity(place_id: PlaceId, segment_size: u64, cache_limit: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::SegmentExceedsCacheCapacity, io::ErrorKind::InvalidInput, "segment exceeds cache capacity"),
    [
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
      ErrorParameter::Unsigned { name: "cache_limit", value: cache_limit },
    ],
  )
}

/// Формирует ошибку `SegmentPathMustBeRelativeToTheDatabaseRoot` с контекстными параметрами.
pub fn err_segment_path_must_be_relative_to_the_database_root(place_id: PlaceId, path: std::path::PathBuf) -> io::Error {
  //
  with_parameters(
    err_new(
      place_id,
      ErrorCode::SegmentPathMustBeRelativeToTheDatabaseRoot,
      io::ErrorKind::InvalidInput,
      "segment path must be relative to the database root",
    ),
    [ErrorParameter::Path { name: "path", value: path }],
  )
}
