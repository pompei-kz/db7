## Development Commands

- `cargo run` builds and runs the application locally.
- `cargo build` compiles a debug executable. Use `cargo build --release` for an optimized build.
- `cargo test --workspace` runs tests for all packages. Use `cargo test --workspace <name>` to filter by test name.
- `cargo fmt --all --check` verifies workspace formatting. Run `cargo fmt --all` to apply it.
- `cargo clippy --workspace --all-targets` lints crate and test code across the workspace.

## Coding Style and Testing

При создании ошибки или первичном преобразовании внешней ошибки присваивайте конкретному месту в коде уникальный `PlaceId`: сгенерируйте случайные десять латинских букв и цифр и передайте их через `p!(...)`. Сохраняйте идентификатор и исходную причину при распространении ошибки; простое распространение не должно добавлять новый идентификатор. В сообщении выводите идентификатор перед текстом в формате `PlaceId :: сообщение`. Проверка workspace должна выявлять повторяющиеся идентификаторы.

Функции формирования ошибок размещайте в `db7-err` и называйте с префиксом `err_`. Группируйте их по назначению в файлах с префиксом `err_` и подходящими названиями; один общий файл для всех функций не обязателен. Функции `err_` импортируйте напрямую и вызывайте без префикса `db7_err::`. Вызов `p!` оставляйте в месте возникновения ошибки и передавайте полученный идентификатор в функцию. Функции, которые только дополняют уже существующую ошибку контекстом, сохраняют её место и не создают новый `PlaceId`.

Каждой ошибке DB7 назначайте категорию из общего `db7_err::ErrorCode` и выводите её числовой код пользователю. Новые коды добавляйте в конец перечисления последовательно, начиная с 1; существующие значения не меняйте. Документируйте варианты по-русски, объясняя причину и условия возникновения. Передавайте значимые параметры ошибки, например путь, имя, идентификатор, фактический и ожидаемый размеры, в структурированном виде; сохраняйте код, параметры, `PlaceId` и причину при распространении. Макрос импортируйте как `p` и вызывайте кратко: `p!(...)`.

Use the indentation configured in `rustfmt.toml`, `snake_case` for modules and functions, and `UpperCamelCase` for types.

Названия структур с собственным двоичным форматом чтения и записи заканчивайте на `_DATA`, например `RowVersionHeader_DATA`. Названия структур битовых полей заканчивайте на `_FLAGS`, например `RowVersion_FLAGS`. Для этих объявлений локально разрешайте `non_camel_case_types`.

In nonempty structs, traits, and enums, leave one blank line after the opening brace or parenthesis and between adjacent fields, items, or variants. Keep documentation comments and attributes attached to their declaration. Apply `#[rustfmt::skip]` to preserve the opening blank line. Write tuple structs with fields on separate lines.

В непустых функциях первой строкой после открывающей фигурной скобки ставьте `//` без текста: она обозначает визуальную пустую строку и сохраняется при запуске `rustfmt`. Разделяйте логические блоки пустыми строками.

Give every local `let` binding an explicit type. For destructuring, annotate the type of the whole pattern. Bindings in `for`, `match`, `if let`, and `while let` take their types from the expression because Rust does not allow type annotations on those patterns.

В цикле `for` выносите выражение после `in` в локальную переменную перед циклом, если выражение занимает несколько строк или содержит более трёх вызовов функций. Выражение можно оставлять после `in`, если оно помещается в одну строку и содержит не более трёх вызовов функций.

Give every closure parameter an explicit type, including ignored parameters. For a destructured parameter, annotate the type of the whole pattern, as in `|(index, item): (usize, &Item)|`.

Put all tests in separate files named `<tested_file_stem>_aatst.rs`. For example, tests for `segment.rs` go in `segment_aatst.rs`. Keep unit test files beside the code they cover and declare their modules with `#[cfg(test)]` and `#[path = "segment_aatst.rs"]` using the actual filename. Place integration test files in the package's `tests/` directory. Add a regression test when fixing behavior the suite does not cover.

Keep test functions in `<tested_file_stem>_aatst.rs`. Move test helpers, fixture types, and test doubles into `<tested_file_stem>_for_tests.rs`, and include that file from the test module. For integration tests, put the helper file in a subdirectory under `tests/` so Cargo treats it as a module.

Name tests for a specific method as `<method_name>__<behavior_description>`, with exactly two underscores after the method name. For example, `allocate_segment__reuses_free_segment` tests `allocate_segment`. For a test covering a broader scenario, use a descriptive name such as `reuses_empty_segments_after_reopen`.

Document every test function in Russian with a `///` comment above its test attribute. Describe the scenario and the expected behavior it verifies.

Structure each test in three phases. Prepare the initial state, call the logic under test, then check the result. Put two consecutive lines containing only `//` immediately before the call block and two immediately after it. Add one blank line before the opening pair and one after the closing pair.

Separate logical groups of statements in the setup and verification phases with blank lines. Keep statements for the same setup step or expected outcome together. Use a comment when it explains a scenario detail that the code alone does not make clear. Add line-by-line comments only when explicitly requested.

```rust
let input: &[u8] = b"";

//
//
let result: bool = input.is_empty();
//
//

assert!(result);
```
