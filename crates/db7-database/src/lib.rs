//! Общие параметры базы данных.
//!
//! Предоставляет тип Database для совместного использования параметров модулями БД. Параметры включают корневой каталог и префиксы файлов WAL и транзакций.

mod aa_database;
mod database_meta;
mod transaction_cursor;

pub use aa_database::Database;
pub use database_meta::{DatabaseFilePrefixes, validate_file_prefix};
pub use db7_err::DatabaseOpenError;
pub use transaction_cursor::TransactionCursor;
