//! Реализация запуска клиента командной строки.
//!
//! Печатает сообщение об отсутствии подключений в переданный поток и сбрасывает его буфер.

use db7_err::p;

use std::io::{self, Write};

/// Выводит текущее сообщение клиента командной строки в `output` и сбрасывает буфер вывода.
///
/// Возвращает ошибку записи или сброса буфера.
pub fn run(output: &mut impl Write) -> io::Result<()> {
  writeln!(output, "Клиент db7. Подключений нет.").map_err(|error: io::Error| {
                                                    db7_err::with_operation(p!(WZsF2EeWEr), error, "запись состояния клиента")
                                                  })?;
  output.flush()
        .map_err(|error: io::Error| db7_err::with_operation(p!(WcS2izM1Pe), error, "сброс вывода клиента"))
}
