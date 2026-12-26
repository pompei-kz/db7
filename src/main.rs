//! Точка входа исполняемого файла DB7.
//!
//! Разбирает аргументы, запускает выбранный режим и преобразует ошибки в ненулевой код завершения.

mod commands;

use std::{error::Error, io, process::ExitCode};

use clap::{CommandFactory, Parser};
use commands::{Arguments, Command};

fn main() -> ExitCode {
  if let Err(error) = run(Arguments::parse()) {
    eprintln!("db7: {error}");
    return ExitCode::FAILURE;
  }
  ExitCode::SUCCESS
}

fn run(arguments: Arguments) -> Result<(), Box<dyn Error>> {
  match arguments.command {
    Some(Command::Server) => db7_server::run(&mut io::stdout()),
    Some(Command::Cli) => Ok(db7_cli::run(&mut io::stdout().lock())?),
    Some(Command::Tui) => Ok(db7_tui::run()?),
    None => Ok(Arguments::command().print_help()?),
  }
}
