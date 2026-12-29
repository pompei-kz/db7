//! Вспомогательные средства тестов предварительного журнала.
//!
//! Задаёт размер сегмента для граничных сценариев и подменяет синхронизацию каталога для проверки сбоев.

use std::{
  io,
  path::{Path, PathBuf},
};

use db7_common::ByteOrder;
use db7_fs::{FileFuture, FileMode, FileSystem, MemoryFileSystem, StorageFile};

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

    FileSystem::open(&self.inner, path, mode)
  }

  #[rustfmt::skip]
  fn sync_directory<'a>(&'a self, directory: &'a Path) -> FileFuture<'a, ()> {

    Box::pin(async move {
      if self.fail_next.swap(false, std::sync::atomic::Ordering::SeqCst) {
        return Err(io::Error::other("simulated directory sync failure"));
      }
      FileSystem::sync_directory(&self.inner, directory).await
    })
  }
}
