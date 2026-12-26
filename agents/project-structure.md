## Project Structure

`db7` is a Rust 2024 Cargo workspace. The root `Cargo.toml` defines the workspace members and the `db7` executable package. `src/main.rs` is the entry point and `src/commands/` defines its command-line arguments. Library packages live in `crates/`: `db7-server`, `db7-cli`, `db7-tui`, `db7-storage`, `db7-fs`, and `db7-segment-cache-mirror`.

Place Rust modules in the owning package's `src/` directory and integration tests in its `tests/` directory. All packages share `Cargo.lock` and the ignored `target/` directory.
