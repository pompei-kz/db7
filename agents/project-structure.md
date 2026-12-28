## Project Structure

`db7` is a Rust 2024 Cargo workspace. The root `Cargo.toml` defines the workspace members and the `db7` executable package. `src/main.rs` is the entry point and `src/commands/` defines its command-line arguments. Library packages live in `crates/`: `db7-server`, `db7-cli`, `db7-tui`, `db7-storage`, `db7-fs`, `db7-common`, `db7-database`, `db7-err`, `db7-segment-cache-mirror`, `db7-wal`, `db7-tr`, and `db7-operation-context`.

Place Rust modules in the owning package's `src/` directory and integration tests in its `tests/` directory. All packages share `Cargo.lock` and the ignored `target/` directory.

Use `lib.rs` only for crate-level documentation and attributes, module declarations, and public re-exports. Put type declarations, constants, functions, and implementations in their own modules.

Start every Rust source file with Rustdoc module documentation written with `//!`. In `lib.rs`, explain the crate’s main purpose and distinguishing features. In other source files, explain the file’s responsibility and relevant implementation details or test scope.

Prefix Rust source files whose main purpose is to define abstractions or structures shared by multiple implementations or modules with `aa_`. Name concrete implementation files after their responsibility.
