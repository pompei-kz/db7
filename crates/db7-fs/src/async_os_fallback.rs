//! Резервная асинхронная файловая система ОС на пуле блокирующих операций.
//!
//! Каждая задача владеет файловым дескриптором и буфером до фактического завершения операции.

use std::{
  ffi::OsString,
  path::{Path, PathBuf},
  sync::Arc,
};

use crate::blocking_storage::{SyncFileSystem, SyncStorageFile};
use crate::file_system::BlockingFileSystem;
use crate::{FileFuture, FileMode, FileSystem, StorageFile};

/// Временная резервная реализация асинхронного файлового доступа через пул блокирующих операций.
pub struct OsFallbackFileSystem;

/// Открытый файловый дескриптор, разделяемый с выполняющимися задачами.
#[rustfmt::skip]
struct AsyncOsFallbackFile {

  /// Дескриптор остаётся открытым до завершения последней операции.
  file: Arc<dyn SyncStorageFile>,

  /// Сериализует операции дескриптора до фактического завершения блокирующей задачи.
  gate: Arc<async_lock::Mutex<()>>,
}

impl AsyncOsFallbackFile {
  #[rustfmt::skip]
  fn schedule<T: Send + 'static>(&self, operation: impl FnOnce(Arc<dyn SyncStorageFile>) -> std::io::Result<T> + Send + 'static) -> FileFuture<'_, T> {

    let file: Arc<dyn SyncStorageFile> = self.file.clone();
    let gate: Arc<async_lock::Mutex<()>> = self.gate.clone();
    Box::pin(async move {
      let guard: async_lock::MutexGuardArc<()> = gate.lock_arc().await;

      blocking::unblock(move || {
        let _guard: async_lock::MutexGuardArc<()> = guard;
        operation(file)
      }).await
    })
  }
}

impl FileSystem for OsFallbackFileSystem {
  #[rustfmt::skip]
  fn canonicalize_directory<'a>(&'a self, path: &'a Path) -> FileFuture<'a, PathBuf> {

    let path: PathBuf = path.to_path_buf();
    Box::pin(async move { blocking::unblock(move || BlockingFileSystem.canonicalize_directory(&path)).await })
  }

  #[rustfmt::skip]
  fn read_dir_names<'a>(&'a self, directory: &'a Path) -> FileFuture<'a, Vec<OsString>> {

    let directory: PathBuf = directory.to_path_buf();
    Box::pin(async move { blocking::unblock(move || BlockingFileSystem.read_dir_names(&directory)).await })
  }

  #[rustfmt::skip]
  fn open<'a>(&'a self, path: &'a Path, mode: FileMode) -> FileFuture<'a, Box<dyn StorageFile>> {

    let path: PathBuf = path.to_path_buf();
    Box::pin(async move {
      let file: Box<dyn SyncStorageFile> = blocking::unblock(move || BlockingFileSystem.open(&path, mode)).await?;
      Ok(Box::new(AsyncOsFallbackFile { file: Arc::from(file), gate: Arc::new(async_lock::Mutex::new(())) }) as Box<dyn StorageFile>)
    })
  }

  #[rustfmt::skip]
  fn sync_directory<'a>(&'a self, directory: &'a Path) -> FileFuture<'a, ()> {

    let directory: PathBuf = directory.to_path_buf();
    Box::pin(async move { blocking::unblock(move || BlockingFileSystem.sync_directory(&directory)).await })
  }
}

impl StorageFile for AsyncOsFallbackFile {
  #[rustfmt::skip]
  fn size_bytes(&self) -> FileFuture<'_, u64> {

    self.schedule(|file: Arc<dyn SyncStorageFile>| file.size_bytes())
  }

  #[rustfmt::skip]
  fn set_len(&self, len: u64) -> FileFuture<'_, ()> {

    self.schedule(move |file: Arc<dyn SyncStorageFile>| file.set_len(len))
  }

  #[rustfmt::skip]
  fn read_exact_at(&self, offset: u64, mut bytes: Vec<u8>) -> FileFuture<'_, Vec<u8>> {

    self.schedule(move |file: Arc<dyn SyncStorageFile>| {
      file.read_exact_at(offset, &mut bytes)?;
      Ok(bytes)
    })
  }

  #[rustfmt::skip]
  fn write_all_at(&self, offset: u64, bytes: Vec<u8>) -> FileFuture<'_, ()> {

    self.schedule(move |file: Arc<dyn SyncStorageFile>| file.write_all_at(offset, &bytes))
  }

  #[rustfmt::skip]
  fn sync_data(&self) -> FileFuture<'_, ()> {

    self.schedule(|file: Arc<dyn SyncStorageFile>| file.sync_data())
  }

  #[rustfmt::skip]
  fn sync_all(&self) -> FileFuture<'_, ()> {

    self.schedule(|file: Arc<dyn SyncStorageFile>| file.sync_all())
  }

  #[rustfmt::skip]
  fn try_lock(&self) -> FileFuture<'_, ()> {

    self.schedule(|file: Arc<dyn SyncStorageFile>| file.try_lock())
  }
}

#[cfg(test)]
#[path = "async_os_fallback_aatst.rs"]
mod tests;
