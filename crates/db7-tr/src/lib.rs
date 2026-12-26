//! Хранилище состояний и родительских ссылок транзакций БД.
//!
//! Выдаёт полные идентификаторы по эпохам и работает с сегментными файлами через зеркало БД.

mod aa_transaction;
mod transaction_meta;
mod transaction_store;

pub use aa_transaction::{TransactionFullId, TransactionOptions, TransactionShortId, TransactionState};
pub use transaction_store::TransactionStore;
