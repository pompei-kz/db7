//! Ошибки компонента app.

use std::io;

/// Формирует ошибку `CommandLineArgumentsInvalid`.
pub fn err_command_line_arguments_invalid(
  place_id: crate::PlaceId,
  source: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> std::io::Error {
  //
  crate::err_new(place_id, crate::ErrorCode::CommandLineArgumentsInvalid, io::ErrorKind::InvalidInput, source)
}
