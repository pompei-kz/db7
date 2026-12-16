use std::process::{Command, Output};

fn db7(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_db7"))
        .args(args)
        .output()
        .expect("launch db7")
}

#[test]
fn shows_general_help_with_commands_and_alias() {
    for args in [&[][..], &["help"][..]] {
        let output = db7(args);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let help = String::from_utf8(output.stdout).unwrap();
        for entry in ["Usage: db7", "help", "server", "[alias: s]", "cli", "tui"] {
            assert!(help.contains(entry), "{entry} missing in {help}");
        }
    }
}

#[test]
fn shows_help_for_each_command_and_resolves_server_alias() {
    for command in ["help", "server", "cli", "tui"] {
        let output = db7(&["help", command]);
        assert!(output.status.success(), "{output:?}");
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains(&format!("Usage: db7 {command}")), "{help}");
    }
    assert_eq!(db7(&["help", "server"]).stdout, db7(&["help", "s"]).stdout);
}

#[test]
fn rejects_unknown_commands_and_extra_arguments() {
    for args in [
        &["unknown"][..],
        &["help", "unknown"][..],
        &["help", "cli", "extra"][..],
        &["server", "extra"][..],
        &["cli", "extra"][..],
        &["tui", "extra"][..],
    ] {
        let output = db7(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn cli_prints_placeholder_and_exits() {
    let output = db7(&["cli"]);
    assert!(output.status.success());
    assert_eq!(output.stdout, "Клиент db7. Подключений нет.\n".as_bytes());
    assert!(output.stderr.is_empty());
}

#[test]
fn tui_requires_an_interactive_terminal() {
    let output = db7(&["tui"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("нужен интерактивный терминал"), "{error}");
}
