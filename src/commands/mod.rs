use clap::{Parser, Subcommand};

/// Аргументы командной строки исполняемого файла `db7`.
#[derive(Parser)]
#[command(about = "Набор команд db7")]
pub struct Arguments {
  /// Команда, выбранная пользователем. При отсутствии команды выводится общая справка.
  #[command(subcommand)]
  pub command: Option<Command>,
}

/// Подкоманды, которые `db7` передаёт серверу или одному из клиентов.
#[derive(Subcommand)]
#[rustfmt::skip]
pub enum Command {

  /// Запустить сервер.
  #[command(visible_alias = "s")]
  Server,

  /// Запустить клиент командной строки.
  Cli,

  /// Открыть терминальный клиент.
  Tui,
}
