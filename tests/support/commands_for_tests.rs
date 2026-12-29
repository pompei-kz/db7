//! Вспомогательный запуск DB7 для тестов командной строки.
//!
//! Запускает тестируемый исполняемый файл и возвращает результат процесса.

use std::process::{Command, Output};

pub(super) fn db7(args: &[&str]) -> Output {
  Command::new(env!("CARGO_BIN_EXE_db7")).args(args)
                                         .output()
                                         .expect("launch db7")
}
