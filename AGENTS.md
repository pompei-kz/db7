# Repository Guidelines

## Project Structure

`db7` is a Rust 2024 command-line application. `Cargo.toml` defines the package and its dependencies, `Cargo.lock` records dependency versions, and `src/main.rs` is the executable entry point. Put new Rust modules in `src/` and integration tests in `tests/`. Cargo generates build output in the ignored `target/` directory.

## Development Commands

- `cargo run` builds and runs the application locally.
- `cargo build` compiles a debug executable. Use `cargo build --release` for an optimized build.
- `cargo test` runs the test suite. Use `cargo test <name>` to filter by test name.
- `cargo fmt --check` verifies formatting. Run `cargo fmt` to apply it.
- `cargo clippy --all-targets` lints application and test code.

## Coding Style and Testing

Use rustfmt's default four-space indentation, `snake_case` for modules and functions, and `UpperCamelCase` for types. Place unit tests in a `#[cfg(test)]` module beside the code they cover. Use descriptive test names, such as `rejects_empty_input`. Add a regression test when fixing behavior the suite does not cover.

## Планы задач

Ведите каждую крупную задачу в `doc/plans/NN-<short-comment>/`. Используйте следующий двузначный номер папки и короткое имя латиницей в kebab-case. Внутри папки присваивайте текстовым материалам следующие свободные номера в порядке появления.

- `NN-prompt-<short-comment>.txt` — исходное задание или поправка пользователя. Копируйте текст дословно. Для поправки выбирайте имя по её сути на английском.
- `NN-PLAN-<short-comment>.md` — самодостаточный план реализации. После поправки обновляйте этот файл на месте.
- `NN-DEVIATIONS-<short-comment>.md` — фактические отклонения, самостоятельные решения и их причины.
- SVG-макеты храните в подкаталоге `svg/` рядом с планом. Ссылайтесь на задания и планы по имени файла.

## Правила коммитов

**Создавайте коммиты только по прямой команде пользователя.** Команда действует только на указанные изменения. Без команды оставляйте изменения в рабочей копии и перечисляйте предлагаемые коммиты с типом, `short-comment` и описанием.

```text
TYPE(short-comment) : Краткое описание задачи по-русски

Подробное описание изменений.
```

Пишите `short-comment` латиницей, разделяя слова дефисами. Если один коммит охватывает несколько задач одного типа, соединяйте их краткие описания знаком `+`. Задачи разных типов оформляйте отдельными коммитами.

- `doc` — документация, `feat` — новая функция, `fix` — исправление, `optim` — улучшение производительности без изменения поведения.
- `test` — автоматические тесты и вспомогательный код, `build` — сборка и запуск, `rules` — правила проекта, `refactor` — реорганизация без изменения поведения.
- `plan` — план, `prompt` — постановка задачи, `devi` — отклонения от плана и самостоятельные решения, `todo` — список задач и непроверенного.

Для `plan`, `prompt` и `devi` используйте имя файла без расширения в `short-comment` и полный путь к файлу в теле коммита. Если подходящего типа нет, объясните почему, предложите варианты и дождитесь решения пользователя. Добавьте согласованный тип в этот раздел перед коммитом.

## Pull Requests

Describe the change and how you verified it. Link the relevant issue when one exists.
