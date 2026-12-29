//! Выбор доступной реализации асинхронной файловой системы ОС.
//!
//! В Linux предпочитает io_uring и явно обозначает переход к пулу блокирующих операций.

use std::{
  ffi::OsString,
  path::{Path, PathBuf},
};

use crate::{FileFuture, FileMode, FileSystem, OsFallbackFileSystem, StorageFile};

/// Используемый механизм асинхронной файловой системы ОС.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub enum OsBackend {

  /// Позиционный ввод-вывод Linux через io_uring.
  IoUring,

  /// Позиционный ввод-вывод Windows через IOCP.
  Iocp,

  /// Операции ОС выполняются в пуле блокирующих задач.
  Blocking,
}

/// Асинхронная файловая система ОС с выбранным механизмом операций.
#[rustfmt::skip]
pub struct OsFileSystem {

  /// Выбранная реализация.
  implementation: Box<dyn FileSystem>,

  /// Механизм выбранной реализации.
  backend: OsBackend,
}

impl OsFileSystem {
  /// Создаёт файловую систему с доступным нативным драйвером либо резервной реализацией.
  #[rustfmt::skip]
  pub fn new() -> Self {

    #[cfg(target_os = "linux")]
    if let Ok(implementation) = crate::LinuxFileSystem::new() {
      return Self { implementation: Box::new(implementation), backend: OsBackend::IoUring };
    }

    #[cfg(target_os = "windows")]
    if let Ok(implementation) = crate::WindowsFileSystem::new() {
      return Self { implementation: Box::new(implementation), backend: OsBackend::Iocp };
    }

    Self { implementation: Box::new(OsFallbackFileSystem), backend: OsBackend::Blocking }
  }

  /// Возвращает выбранный механизм файловых операций.
  #[rustfmt::skip]
  pub fn backend(&self) -> OsBackend {

    self.backend
  }
}

impl Default for OsFileSystem {
  #[rustfmt::skip]
  fn default() -> Self {

    Self::new()
  }
}

impl FileSystem for OsFileSystem {
  #[rustfmt::skip]
  fn canonicalize_directory<'a>(&'a self, path: &'a Path) -> FileFuture<'a, PathBuf> {

    self.implementation.canonicalize_directory(path)
  }

  #[rustfmt::skip]
  fn read_dir_names<'a>(&'a self, directory: &'a Path) -> FileFuture<'a, Vec<OsString>> {

    self.implementation.read_dir_names(directory)
  }

  #[rustfmt::skip]
  fn open<'a>(&'a self, path: &'a Path, mode: FileMode) -> FileFuture<'a, Box<dyn StorageFile>> {

    self.implementation.open(path, mode)
  }

  #[rustfmt::skip]
  fn sync_directory<'a>(&'a self, directory: &'a Path) -> FileFuture<'a, ()> {

    self.implementation.sync_directory(directory)
  }
}

#[cfg(test)]
#[path = "async_os_file_system_aatst.rs"]
mod tests;
