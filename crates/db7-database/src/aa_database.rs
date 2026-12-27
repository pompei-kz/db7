//! Параметры экземпляра базы данных.
//!
//! Хранит абсолютный канонический путь к корню БД и параметры именования файлов.

use std::{
  io,
  path::{Path, PathBuf},
};

use db7_fs::FileSystem;

use crate::{DatabaseFilePrefixes, database_meta};

/// Параметры экземпляра БД, общие для её модулей.
#[rustfmt::skip]
pub struct Database {

  /// Абсолютный канонический путь к корню БД.
  root: PathBuf,

  /// Настроенные префиксы файлов WAL и транзакций.
  prefixes: DatabaseFilePrefixes,
}

impl Database {
  /// Создаёт параметры БД для каталога `root`, разрешая его путь через указанную файловую систему.
  /// Использует стандартные префиксы. Для чтения сохранённых префиксов вызовите [`Self::open`].
  pub fn new(root: impl AsRef<Path>, file_system: &dyn FileSystem) -> io::Result<Self> {
    Ok(Self {
      root: Self::absolute_root(root.as_ref(), file_system)?,
      prefixes: DatabaseFilePrefixes::default(),
    })
  }

  /// Сохраняет префиксы в новом файле db.meta и возвращает параметры БД.
  /// Для существующей БД передайте фактические префиксы файлов при первой инициализации метаданных.
  pub fn create(root: impl AsRef<Path>, prefixes: DatabaseFilePrefixes, file_system: &dyn FileSystem) -> io::Result<Self> {
    let root: PathBuf = Self::absolute_root(root.as_ref(), file_system)?;
    database_meta::write(&root, file_system, &prefixes)?;
    Ok(Self { root, prefixes })
  }

  /// Открывает параметры БД из существующего файла db.meta.
  pub fn open(root: impl AsRef<Path>, file_system: &dyn FileSystem) -> io::Result<Self> {
    let root: PathBuf = Self::absolute_root(root.as_ref(), file_system)?;
    let prefixes: DatabaseFilePrefixes = database_meta::read(&root, file_system)?;
    Ok(Self { root, prefixes })
  }

  /// Возвращает префиксы файлов WAL и транзакций.
  pub fn file_prefixes(&self) -> &DatabaseFilePrefixes {
    &self.prefixes
  }

  fn absolute_root(root: &Path, file_system: &dyn FileSystem) -> io::Result<PathBuf> {
    let root: PathBuf = file_system.canonicalize_directory(root)?;
    if !root.is_absolute() {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "database root must be absolute"));
    }
    Ok(root)
  }

  /// Возвращает абсолютный путь к корню БД.
  pub fn root(&self) -> &Path {
    &self.root
  }
}
