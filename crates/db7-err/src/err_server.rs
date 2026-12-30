//! Ошибки компонентов server с параметрами.

use std::io;

use crate::{ErrorCode, ErrorParameter, PlaceId, err_other, with_parameters};

/// Формирует ошибку `ServerThreadPanicked` с контекстными параметрами.
pub fn err_server_thread_panicked(place_id: PlaceId, thread: String, panic: String) -> io::Error {
  //
  with_parameters(
    err_other(place_id, ErrorCode::ServerThreadPanicked, "Поток сервера аварийно завершился."),
    [
      ErrorParameter::Text { name: "thread", value: thread },
      ErrorParameter::Text { name: "panic", value: panic },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_signal_handler_registration_failed(
  place_id: crate::PlaceId,
  source: impl Into<Box<dyn std::error::Error + Send + Sync>>,
  signal: String,
) -> io::Error {
  //
  crate::with_parameters(
    crate::err_other(place_id, ErrorCode::SignalHandlerRegistrationFailed, source),
    [ErrorParameter::Text { name: "signal", value: signal }],
  )
}
