//! Вспомогательные средства тестов предварительного журнала.
//!
//! Задаёт размер сегмента для граничных сценариев и подменяет синхронизацию каталога для проверки сбоев.

use std::{
  io,
  path::{Path, PathBuf},
};

use db7_common::ByteOrder;
use db7_fs::{FileMode, FileSystem, MemoryFileSystem, StorageFile};

use crate::WalOptions;

pub(super) fn options(order: ByteOrder) -> WalOptions {
  WalOptions { byte_order: order, segment_size_bytes: 16, segment_count_on_file: 1 }
}

/// Файловая система для отказа при синхронизации каталога между записью сегментов и публикацией метаданных WAL.
#[derive(Default)]
#[rustfmt::skip]
pub(super) struct FailingDirectorySync {

  /// Файлы тестовой БД.
  pub(super) inner: MemoryFileSystem,

  /// Разрешает один запланированный отказ.
  pub(super) fail_next: std::sync::atomic::AtomicBool,
}

impl FileSystem for FailingDirectorySync {
  fn canonicalize_directory(&self, path: &Path) -> io::Result<PathBuf> {
    self.inner
        .canonicalize_directory(path)
  }

  fn read_dir_names(&self, directory: &Path) -> io::Result<Vec<std::ffi::OsString>> {
    self.inner
        .read_dir_names(directory)
  }

  fn open(&self, path: &Path, mode: FileMode) -> io::Result<Box<dyn StorageFile>> {
    self.inner
        .open(path, mode)
  }

  fn sync_directory(&self, directory: &Path) -> io::Result<()> {
    if self.fail_next
           .swap(false, std::sync::atomic::Ordering::SeqCst)
    {
      return Err(io::Error::other("simulated directory sync failure"));
    }
    self.inner
        .sync_directory(directory)
  }
}
