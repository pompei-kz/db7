//! Ошибки транзакционного заголовка кортежа.

use std::{fmt::Display, io};

use crate::{ErrorCode, ErrorParameter, PlaceId, err_invalid_data, err_reclassify, with_parameter, with_parameters};

/// Создаёт ошибку усечённого транзакционного заголовка кортежа.
pub fn err_incomplete_tuple_header(place_id: PlaceId, actual_size: usize, expected_size: usize) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::IncompleteRowVersionHeader, "incomplete row version header"),
    [
      ErrorParameter::Unsigned { name: "actual_size", value: actual_size as u64 },
      ErrorParameter::Unsigned { name: "expected_size", value: expected_size as u64 },
    ],
  )
}

/// Создаёт ошибку некорректного транзакционного заголовка, сохраняя причину.
pub fn err_invalid_tuple_header(place_id: PlaceId, error: impl Display, header_size: usize) -> io::Error {
  //
  with_parameter(
    err_reclassify(
      place_id,
      ErrorCode::InvalidRowVersionHeader,
      io::ErrorKind::InvalidData,
      "invalid row version header",
      io::Error::new(io::ErrorKind::InvalidData, error.to_string()),
    ),
    ErrorParameter::Unsigned { name: "header_size", value: header_size as u64 },
  )
}

/// Создаёт ошибку ненулевых зарезервированных флагов заголовка кортежа.
pub fn err_tuple_header_reserved_flags(place_id: PlaceId, reserved_flags: u8) -> io::Error {
  //
  with_parameter(
    err_invalid_data(place_id, ErrorCode::InvalidRowVersionHeader, "invalid row version header"),
    ErrorParameter::Unsigned { name: "reserved_flags", value: reserved_flags.into() },
  )
}
