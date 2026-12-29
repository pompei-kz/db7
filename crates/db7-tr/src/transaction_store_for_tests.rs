//! Вспомогательные средства тестов хранилища транзакций.
//!
//! Задаёт компактную раскладку и файловую систему с одноразовыми отказами.

use std::{
  io,
  path::{Path, PathBuf},
  sync::atomic::{AtomicU8, Ordering},
};

use db7_fs::{FileFuture, FileMode, FileSystem, MemoryFileSystem, StorageFile};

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
  #[rustfmt::skip]
  fn canonicalize_directory<'a>(&'a self, path: &'a Path) -> FileFuture<'a, PathBuf> {

    FileSystem::canonicalize_directory(&self.inner, path)
  }

  #[rustfmt::skip]
  fn read_dir_names<'a>(&'a self, directory: &'a Path) -> FileFuture<'a, Vec<std::ffi::OsString>> {

    FileSystem::read_dir_names(&self.inner, directory)
  }

  #[rustfmt::skip]
  fn open<'a>(&'a self, path: &'a Path, mode: FileMode) -> FileFuture<'a, Box<dyn StorageFile>> {

    Box::pin(async move {
      if matches!(mode, FileMode::Write) && path.ends_with("tr.parent.2") && self.fault.compare_exchange(1, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
        return Err(io::Error::other("simulated transaction parent write failure"));
      }
      FileSystem::open(&self.inner, path, mode).await
    })
  }

  #[rustfmt::skip]
  fn sync_directory<'a>(&'a self, directory: &'a Path) -> FileFuture<'a, ()> {

    Box::pin(async move {
      if self.fault.compare_exchange(2, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
        return Err(io::Error::other("simulated failure before publishing the transaction ID"));
      }
      FileSystem::sync_directory(&self.inner, directory).await
    })
  }
}
