## Development Commands

- `cargo run` builds and runs the application locally.
- `cargo build` compiles a debug executable. Use `cargo build --release` for an optimized build.
- `cargo test` runs the test suite. Use `cargo test <name>` to filter by test name.
- `cargo fmt --check` verifies formatting. Run `cargo fmt` to apply it.
- `cargo clippy --all-targets` lints application and test code.

## Coding Style and Testing

Use rustfmt's default four-space indentation, `snake_case` for modules and functions, and `UpperCamelCase` for types. Place unit tests in a `#[cfg(test)]` module beside the code they cover. Use descriptive test names, such as `rejects_empty_input`. Add a regression test when fixing behavior the suite does not cover.
