//! Предварительный журнал БД.
//!
//! Хранит последовательность записей в сегментных файлах и поддерживает подтверждение записи и повтор с опорной позиции.

mod aa_wal;
mod wal;
mod wal_meta;

pub use aa_wal::{WalMeta, WalOptions, WalRecord, WalRecordRef_DATA};
pub use wal::Wal;
