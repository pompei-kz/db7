//! Точка входа исполняемого файла DB7.
//!
//! Разбирает аргументы, запускает выбранный режим и преобразует ошибки в ненулевой код завершения.

use db7_err::{err_command_line_arguments_invalid, err_with_operation, p};

mod commands;

use std::{error::Error, io, process::ExitCode};

use clap::{CommandFactory, Parser};
use commands::{Arguments, Command};

fn main() -> ExitCode {
  //
  let arguments: Arguments = match Arguments::try_parse() {
    Ok(arguments) => arguments,
    Err(error) if matches!(error.kind(), clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion) => {
      if let Err(error) = error.print() {
        eprintln!("db7: {}", err_with_operation(p!(WE3mcx8rh2), error, "вывод справки командной строки"));
        return ExitCode::FAILURE;
      }
      return ExitCode::SUCCESS;
    }
    Err(error) => {
      eprintln!("{}", err_command_line_arguments_invalid(p!(b2MEkR9pHD), error));
      return ExitCode::from(2);
    }
  };
  if let Err(error) = run(arguments) {
    eprintln!("db7: {error}");
    return ExitCode::FAILURE;
  }
  ExitCode::SUCCESS
}

fn run(arguments: Arguments) -> Result<(), Box<dyn Error>> {
  //
  match arguments.command {
    Some(Command::Server) => db7_server::run(&mut io::stdout()),
    Some(Command::Cli) => Ok(db7_cli::run(&mut io::stdout().lock())?),
    Some(Command::Tui) => Ok(db7_tui::run()?),
    None => Ok(
      Arguments::command()
        .print_help()
        .map_err(|error: io::Error| err_with_operation(p!(kihZBuLop9), error, "вывод общей справки"))?,
    ),
  }
}
