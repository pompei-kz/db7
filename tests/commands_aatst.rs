//! Интеграционные проверки командной строки DB7.
//!
//! Запускают собранный исполняемый файл и проверяют справку, алиасы, вывод и коды завершения.

use std::process::Output;

#[path = "support/commands_for_tests.rs"]
mod support;

use support::db7;

/// Проверяет, что запуск без аргументов и команда help показывают общую справку со списком команд и алиасом s.
#[test]
fn shows_general_help_with_commands_and_alias() {
  let expected_entries: [&str; 6] = ["Usage: db7", "help", "server", "[alias: s]", "cli", "tui"];
  let cases: [&[&str]; 2] = [&[], &["help"]];

  //
  //
  let outputs: [Output; 2] = cases.map(db7);
  //
  //

  for output in outputs {
    assert!(output.status
                  .success());
    assert!(output.stderr
                  .is_empty());

    let help: String = String::from_utf8(output.stdout).unwrap();
    for entry in expected_entries {
      assert!(help.contains(entry), "{entry} missing in {help}");
    }
  }
}

/// Проверяет справку каждой команды и совпадение вывода для help server и help s.
#[test]
fn shows_help_for_each_command_and_resolves_server_alias() {
  let commands: [&str; 4] = ["help", "server", "cli", "tui"];

  //
  //
  let outputs: [Output; 4] = commands.map(|command: &str| db7(&["help", command]));
  let alias: Output = db7(&["help", "s"]);
  //
  //

  assert_eq!(outputs[1].stdout, alias.stdout);

  for (command, output) in commands.into_iter()
                                   .zip(outputs)
  {
    assert!(output.status
                  .success(),
            "{output:?}");

    let help: String = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains(&format!("Usage: db7 {command}")), "{help}");
  }
}

/// Проверяет, что неизвестные команды и лишние аргументы дают код выхода 2 и сообщение в stderr.
#[test]
fn rejects_unknown_commands_and_extra_arguments() {
  let cases: [&[&str]; 6] = [&["unknown"],
                             &["help", "unknown"],
                             &["help", "cli", "extra"],
                             &["server", "extra"],
                             &["cli", "extra"],
                             &["tui", "extra"]];

  //
  //
  let outputs: [Output; 6] = cases.map(db7);
  //
  //

  for (args, output) in cases.into_iter()
                             .zip(outputs)
  {
    assert_eq!(output.status
                     .code(),
               Some(2),
               "{args:?}");

    assert!(output.stdout
                  .is_empty(),
            "{args:?}");
    assert!(!output.stderr
                   .is_empty(),
            "{args:?}");
    let error: String = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(error.starts_with(&format!("b2MEkR9pHD :: [{}] ", db7_err::ErrorCode::CommandLineArgumentsInvalid.number())),
            "{error}");
  }
}

/// Проверяет, что CLI печатает сообщение об отсутствии подключений и успешно завершается.
#[test]
fn cli_prints_placeholder_and_exits() {
  let args: [&str; 1] = ["cli"];

  //
  //
  let output: Output = db7(&args);
  //
  //

  assert!(output.status
                .success());

  assert_eq!(output.stdout, "Клиент db7. Подключений нет.\n".as_bytes());
  assert!(output.stderr
                .is_empty());
}

/// Проверяет, что TUI при запуске без интерактивного терминала сообщает об ошибке и завершает работу с кодом 1.
#[test]
fn tui_requires_an_interactive_terminal() {
  let args: [&str; 1] = ["tui"];

  //
  //
  let output: Output = db7(&args);
  //
  //

  assert_eq!(output.status
                   .code(),
             Some(1));

  assert!(output.stdout
                .is_empty());

  let error: String = String::from_utf8(output.stderr).unwrap();
  assert!(error.contains("нужен интерактивный терминал"), "{error}");
  assert!(error.contains("stdin_is_terminal: false"), "{error}");
  assert!(error.contains("stdout_is_terminal: false"), "{error}");
}
