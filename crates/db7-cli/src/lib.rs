use std::io::{self, Write};

/// Выводит текущее сообщение клиента командной строки в `output` и сбрасывает буфер вывода.
///
/// Возвращает ошибку записи или сброса буфера.
pub fn run(output: &mut impl Write) -> io::Result<()> {
  writeln!(output, "Клиент db7. Подключений нет.")?;
  output.flush()
}
