//! Общие ошибки некорректных данных и аргументов.

use std::io;

use crate::{ErrorCode, PlaceId, err_new};

/// Создаёт ошибку некорректных данных.
pub fn err_invalid_data(place_id: PlaceId, code: ErrorCode, message: &'static str) -> io::Error {
  //
  err_new(place_id, code, io::ErrorKind::InvalidData, message)
}

/// Создаёт ошибку некорректного аргумента.
pub fn err_invalid_input(place_id: PlaceId, code: ErrorCode, message: &'static str) -> io::Error {
  //
  err_new(place_id, code, io::ErrorKind::InvalidInput, message)
}
