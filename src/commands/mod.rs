use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(about = "Набор команд db7")]
pub struct Arguments {
  /// Команда, выбранная пользователем. При отсутствии команды выводится общая справка.
  #[command(subcommand)]
  pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
  /// Запустить сервер.
  #[command(visible_alias = "s")]
  Server,
  /// Запустить клиент командной строки.
  Cli,
  /// Открыть терминальный клиент.
  Tui,
}
