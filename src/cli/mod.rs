use std::io::{self, Write};

pub fn run(output: &mut impl Write) -> io::Result<()> {
  writeln!(output, "Клиент db7. Подключений нет.")?;
  output.flush()
}
