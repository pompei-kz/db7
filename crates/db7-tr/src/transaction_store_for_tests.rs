//! Вспомогательные средства тестов хранилища транзакций.
//!
//! Задаёт компактную раскладку и файловую систему с одноразовыми отказами.

use std::{
  io,
  path::{Path, PathBuf},
  sync::atomic::{AtomicU8, Ordering},
};

use db7_fs::{FileMode, FileSystem, MemoryFileSystem, StorageFile};

use crate::TransactionOptions;

pub(super) fn test_options() -> TransactionOptions {
  TransactionOptions { segment_size_bytes: 4, segment_count_in_file: 1 }
}

/// Файловая система с одноразовым отказом выделения файла или синхронизации перед публикацией.
#[derive(Default)]
#[rustfmt::skip]
pub(super) struct FailingFileSystem {

  /// Файлы тестовой БД.
  pub(super) inner: MemoryFileSystem,

  /// Точка отказа. Код 1 относится к файлу родителя, код 2 — к синхронизации каталога.
  pub(super) fault: AtomicU8,
}

impl FileSystem for FailingFileSystem {
  fn canonicalize_directory(&self, path: &Path) -> io::Result<PathBuf> {
    self.inner
        .canonicalize_directory(path)
  }

  fn read_dir_names(&self, directory: &Path) -> io::Result<Vec<std::ffi::OsString>> {
    self.inner
        .read_dir_names(directory)
  }

  fn open(&self, path: &Path, mode: FileMode) -> io::Result<Box<dyn StorageFile>> {
    if matches!(mode, FileMode::Write)
       && path.ends_with("tr.parent.2")
       && self.fault
              .compare_exchange(1, 0, Ordering::SeqCst, Ordering::SeqCst)
              .is_ok()
    {
      return Err(io::Error::other("simulated transaction parent write failure"));
    }
    self.inner
        .open(path, mode)
  }

  fn sync_directory(&self, directory: &Path) -> io::Result<()> {
    if self.fault
           .compare_exchange(2, 0, Ordering::SeqCst, Ordering::SeqCst)
           .is_ok()
    {
      return Err(io::Error::other("simulated failure before publishing the transaction ID"));
    }
    self.inner
        .sync_directory(directory)
  }
}
