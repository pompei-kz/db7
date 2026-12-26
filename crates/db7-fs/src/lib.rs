//! Общий интерфейс файловой системы для пакетов БД.

mod aa_storage;
mod file_system;

pub use aa_storage::{FileMode, FileSystem, StorageFile};
pub use file_system::OsFileSystem;

#[cfg(any(test, feature = "test-support"))]
mod memory;

#[cfg(any(test, feature = "test-support"))]
pub use memory::MemoryFileSystem;
