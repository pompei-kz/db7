//! Ошибки компонентов tui с параметрами.

use std::io;

use crate::{ErrorCode, ErrorParameter, PlaceId, err_other, with_parameters};

/// Формирует ошибку `TuiRequiresInteractiveTerminal` с контекстными параметрами.
pub fn err_tui_requires_interactive_terminal(place_id: PlaceId, stdin_is_terminal: bool, stdout_is_terminal: bool) -> io::Error {
  //
  with_parameters(
    err_other(place_id, ErrorCode::TuiRequiresInteractiveTerminal, "Для TUI нужен интерактивный терминал."),
    [
      ErrorParameter::Boolean { name: "stdin_is_terminal", value: stdin_is_terminal },
      ErrorParameter::Boolean { name: "stdout_is_terminal", value: stdout_is_terminal },
    ],
  )
}
