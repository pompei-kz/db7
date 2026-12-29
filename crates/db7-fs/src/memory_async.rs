//! Асинхронный интерфейс тестовой файловой системы в памяти.
//!
//! Использует то же состояние и правила доступа, что и существующая реализация в памяти.

use std::{
  ffi::OsString,
  path::{Path, PathBuf},
};

use crate::blocking_storage::{SyncFileSystem, SyncStorageFile};
use crate::{FileFuture, FileMode, FileSystem, MemoryFileSystem, StorageFile};

/// Асинхронный дескриптор файла тестового хранилища.
#[rustfmt::skip]
struct MemoryAsyncFile {

  /// Открытый дескриптор, разделяющий содержимое и блокировки с другими дескрипторами.
  file: Box<dyn SyncStorageFile>,
}

impl FileSystem for MemoryFileSystem {
  #[rustfmt::skip]
  fn canonicalize_directory<'a>(&'a self, path: &'a Path) -> FileFuture<'a, PathBuf> {

    Box::pin(async move { SyncFileSystem::canonicalize_directory(self, path) })
  }

  #[rustfmt::skip]
  fn read_dir_names<'a>(&'a self, directory: &'a Path) -> FileFuture<'a, Vec<OsString>> {

    Box::pin(async move { SyncFileSystem::read_dir_names(self, directory) })
  }

  #[rustfmt::skip]
  fn open<'a>(&'a self, path: &'a Path, mode: FileMode) -> FileFuture<'a, Box<dyn StorageFile>> {

    Box::pin(async move {
      let file: Box<dyn SyncStorageFile> = SyncFileSystem::open(self, path, mode)?;
      Ok(Box::new(MemoryAsyncFile { file }) as Box<dyn StorageFile>)
    })
  }

  #[rustfmt::skip]
  fn sync_directory<'a>(&'a self, directory: &'a Path) -> FileFuture<'a, ()> {

    Box::pin(async move { SyncFileSystem::sync_directory(self, directory) })
  }
}

impl StorageFile for MemoryAsyncFile {
  #[rustfmt::skip]
  fn size_bytes(&self) -> FileFuture<'_, u64> {

    Box::pin(async move { self.file.size_bytes() })
  }

  #[rustfmt::skip]
  fn set_len(&self, len: u64) -> FileFuture<'_, ()> {

    Box::pin(async move { self.file.set_len(len) })
  }

  #[rustfmt::skip]
  fn read_exact_at(&self, offset: u64, mut bytes: Vec<u8>) -> FileFuture<'_, Vec<u8>> {

    Box::pin(async move {
      self.file.read_exact_at(offset, &mut bytes)?;
      Ok(bytes)
    })
  }

  #[rustfmt::skip]
  fn write_all_at(&self, offset: u64, bytes: Vec<u8>) -> FileFuture<'_, ()> {

    Box::pin(async move { self.file.write_all_at(offset, &bytes) })
  }

  #[rustfmt::skip]
  fn sync_data(&self) -> FileFuture<'_, ()> {

    Box::pin(async move { self.file.sync_data() })
  }

  #[rustfmt::skip]
  fn sync_all(&self) -> FileFuture<'_, ()> {

    Box::pin(async move { self.file.sync_all() })
  }

  #[rustfmt::skip]
  fn try_lock(&self) -> FileFuture<'_, ()> {

    Box::pin(async move { self.file.try_lock() })
  }
}

#[cfg(test)]
#[path = "memory_async_aatst.rs"]
mod tests;
