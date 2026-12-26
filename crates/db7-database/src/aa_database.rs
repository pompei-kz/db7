//! Параметры экземпляра базы данных.
//!
//! Хранит абсолютный канонический путь к корню БД, полученный через выбранную файловую систему.

use std::{
  io,
  path::{Path, PathBuf},
};

use db7_fs::FileSystem;

/// Параметры экземпляра БД, общие для её модулей.
pub struct Database {
  /// Абсолютный канонический путь к корню БД.
  root: PathBuf,
}

impl Database {
  /// Создаёт параметры БД для каталога `root`, разрешая его путь через указанную файловую систему.
  /// Возвращает ошибку, если абсолютный путь к каталогу получить не удалось.
  pub fn new(root: impl AsRef<Path>, file_system: &dyn FileSystem) -> io::Result<Self> {
    let root: PathBuf = file_system.canonicalize_directory(root.as_ref())?;
    if !root.is_absolute() {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "database root must be absolute"));
    }
    Ok(Self { root })
  }

  /// Возвращает абсолютный путь к корню БД.
  pub fn root(&self) -> &Path {
    &self.root
  }
}
