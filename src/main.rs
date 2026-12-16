mod cli;
mod commands;
mod server;
mod tui;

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
    Some(Command::Server) => server::run(&mut io::stdout()),
    Some(Command::Cli) => Ok(cli::run(&mut io::stdout().lock())?),
    Some(Command::Tui) => Ok(tui::run()?),
    None => Ok(Arguments::command().print_help()?),
  }
}
