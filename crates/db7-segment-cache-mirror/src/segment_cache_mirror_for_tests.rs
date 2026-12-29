//! Вспомогательные средства для тестов зеркала сегментов.
//!
//! Задаёт ключи сегментов и управляемую задержку файловой записи.

use crate::SegmentKey;

pub(super) fn key(offset: u64) -> SegmentKey {
  SegmentKey { line: 0, path: PathBuf::from("segments"), offset }
}

use std::{
  ffi::OsString,
  path::{Path, PathBuf},
  sync::Arc,
};

use db7_err::p;
use db7_fs::{FileFuture, FileMode, FileSystem, MemoryFileSystem, StorageFile};

/// Файловая система с задержкой записи.
#[rustfmt::skip]
pub(super) struct DelayedFileSystem {

  /// Файловая система, хранящая содержимое.
  pub(super) inner: Arc<MemoryFileSystem>,

  /// Уведомление о начале записи.
  pub(super) started: async_channel::Sender<()>,

  /// Разрешение продолжить запись.
  pub(super) release: async_channel::Receiver<()>,
}

/// Дескриптор с управляемой задержкой записи.
#[rustfmt::skip]
struct DelayedFile {

  /// Фактический дескриптор.
  inner: Box<dyn StorageFile>,

  /// Уведомление о начале записи.
  started: async_channel::Sender<()>,

  /// Разрешение продолжить запись.
  release: async_channel::Receiver<()>,
}

impl FileSystem for DelayedFileSystem {
  #[rustfmt::skip]
  fn canonicalize_directory<'a>(&'a self, path: &'a Path) -> FileFuture<'a, PathBuf> {

    FileSystem::canonicalize_directory(self.inner.as_ref(), path)
  }

  #[rustfmt::skip]
  fn read_dir_names<'a>(&'a self, path: &'a Path) -> FileFuture<'a, Vec<OsString>> {

    FileSystem::read_dir_names(self.inner.as_ref(), path)
  }

  #[rustfmt::skip]
  fn open<'a>(&'a self, path: &'a Path, mode: FileMode) -> FileFuture<'a, Box<dyn StorageFile>> {

    Box::pin(async move {
      let inner: Box<dyn StorageFile> = FileSystem::open(self.inner.as_ref(), path, mode).await?;
      Ok(Box::new(DelayedFile { inner, started: self.started.clone(), release: self.release.clone() }) as Box<dyn StorageFile>)
    })
  }

  #[rustfmt::skip]
  fn sync_directory<'a>(&'a self, path: &'a Path) -> FileFuture<'a, ()> {

    FileSystem::sync_directory(self.inner.as_ref(), path)
  }
}

impl StorageFile for DelayedFile {
  #[rustfmt::skip]
  fn size_bytes(&self) -> FileFuture<'_, u64> {

    self.inner.size_bytes()
  }

  #[rustfmt::skip]
  fn set_len(&self, len: u64) -> FileFuture<'_, ()> {

    self.inner.set_len(len)
  }

  #[rustfmt::skip]
  fn read_exact_at(&self, offset: u64, bytes: Vec<u8>) -> FileFuture<'_, Vec<u8>> {

    self.inner.read_exact_at(offset, bytes)
  }

  #[rustfmt::skip]
  fn write_all_at(&self, offset: u64, bytes: Vec<u8>) -> FileFuture<'_, ()> {

    Box::pin(async move {
      self.started.send(()).await.map_err(|error: async_channel::SendError<()>| db7_err::with_operation(p!(pNDs5x2iEz), std::io::Error::other(error), "уведомление о записи"))?;
      self.release.recv().await.map_err(|error: async_channel::RecvError| db7_err::with_operation(p!(Wc9qP8s1Gk), std::io::Error::other(error), "ожидание записи"))?;
      self.inner.write_all_at(offset, bytes).await
    })
  }

  #[rustfmt::skip]
  fn sync_data(&self) -> FileFuture<'_, ()> {

    self.inner.sync_data()
  }

  #[rustfmt::skip]
  fn sync_all(&self) -> FileFuture<'_, ()> {

    self.inner.sync_all()
  }

  #[rustfmt::skip]
  fn try_lock(&self) -> FileFuture<'_, ()> {

    self.inner.try_lock()
  }
}
