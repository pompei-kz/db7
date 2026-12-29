//! Общий интерфейс файловой системы для пакетов БД.
//!
//! Экспортирует типы для работы с файлами через ОС. Реализация в памяти доступна через возможность `test-support`.

mod aa_storage;
mod async_os_fallback;
mod async_os_file_system;
mod blocking_storage;
mod file_system;
mod io_completion;

#[cfg(target_os = "linux")]
mod linux_file_system;
#[cfg(target_os = "linux")]
mod linux_uring;
#[cfg(target_os = "windows")]
mod windows_file_system;
#[cfg(target_os = "windows")]
mod windows_iocp;

pub use aa_storage::{FileFuture, FileMode, FileSystem, StorageFile};
pub use async_os_fallback::OsFallbackFileSystem;
pub use async_os_file_system::{OsBackend, OsFileSystem};
pub use io_completion::complete_io;
#[cfg(target_os = "linux")]
pub use linux_file_system::LinuxFileSystem;
#[cfg(target_os = "windows")]
pub use windows_file_system::WindowsFileSystem;

#[cfg(any(test, feature = "test-support"))]
mod memory;

#[cfg(any(test, feature = "test-support"))]
mod memory_async;

#[cfg(any(test, feature = "test-support"))]
pub use memory::MemoryFileSystem;
