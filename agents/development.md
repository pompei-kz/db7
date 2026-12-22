## Development Commands

- `cargo run` builds and runs the application locally.
- `cargo build` compiles a debug executable. Use `cargo build --release` for an optimized build.
- `cargo test` runs the test suite. Use `cargo test <name>` to filter by test name.
- `cargo fmt --check` verifies formatting. Run `cargo fmt` to apply it.
- `cargo clippy --all-targets` lints application and test code.

## Coding Style and Testing

Use rustfmt's default four-space indentation, `snake_case` for modules and functions, and `UpperCamelCase` for types. Put all tests in separate files named `<tested_file_stem>_tst.rs`. For example, tests for `segment.rs` go in `segment_tst.rs`. Keep unit test files beside the code they cover and declare their modules under `#[cfg(test)]`. Place integration test files in the package's `tests/` directory. Use descriptive test names, such as `rejects_empty_input`. Add a regression test when fixing behavior the suite does not cover.
