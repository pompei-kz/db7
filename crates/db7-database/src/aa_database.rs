//! Параметры экземпляра базы данных.
//!
//! Хранит абсолютный канонический путь к корню БД и параметры именования файлов.

use std::{
  io,
  path::{Path, PathBuf},
};

use db7_err::p;
use db7_fs::FileSystem;

use crate::{DatabaseFilePrefixes, DatabaseOpenError, database_meta};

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
  pub fn open(root: impl AsRef<Path>, file_system: &dyn FileSystem) -> Result<Self, DatabaseOpenError> {
    let root: PathBuf =
      Self::absolute_root(root.as_ref(), file_system).map_err(|error: io::Error| DatabaseOpenError::root(p!(bReGWJ5hIi), error))?;
    let prefixes: DatabaseFilePrefixes =
      database_meta::read(&root, file_system).map_err(|error: io::Error| DatabaseOpenError::metadata(p!(Pq0zaLIZSo), error))?;
    Ok(Self { root, prefixes })
  }

  /// Открывает сохранённые параметры БД или использует стандартные, если файл метаданных отсутствует.
  /// Не записывает файл метаданных; остальные ошибки открытия передаются вызывающему коду.
  pub fn open_or_new(root: impl AsRef<Path>, file_system: &dyn FileSystem) -> io::Result<Self> {
    let root: &Path = root.as_ref();
    match Self::open(root, file_system) {
      Ok(database) => Ok(database),
      Err(DatabaseOpenError::MetadataNotFound(_, _)) => Self::new(root, file_system),
      Err(error @ DatabaseOpenError::RootNotFound(_, _)) => Err(error.into()),
      Err(error @ DatabaseOpenError::Other(_, _)) => Err(error.into()),
    }
  }

  /// Возвращает префиксы файлов WAL и транзакций.
  pub fn file_prefixes(&self) -> &DatabaseFilePrefixes {
    &self.prefixes
  }

  fn absolute_root(root: &Path, file_system: &dyn FileSystem) -> io::Result<PathBuf> {
    let canonical_root: PathBuf = file_system
      .canonicalize_directory(root)
      .map_err(|error: io::Error| db7_err::with_path(p!(BmnTWXvXyW), error, root))?;
    if !canonical_root.is_absolute() {
      return Err(
        db7_err::DbError::new(
          db7_err::ErrorCode::DatabaseRootMustBeAbsolute,
          p!(l1WCLVO8pA),
          "database root must be absolute",
          vec![
            db7_err::ErrorParameter::Path {
              name: "path",
              value: canonical_root,
            },
            db7_err::ErrorParameter::Path {
              name: "requested_path",
              value: root.to_path_buf(),
            },
          ],
        )
        .into_io(io::ErrorKind::InvalidInput),
      );
    }
    Ok(canonical_root)
  }

  /// Возвращает абсолютный путь к корню БД.
  pub fn root(&self) -> &Path {
    &self.root
  }
}

#[cfg(test)]
#[path = "aa_database_aatst.rs"]
mod tests;
