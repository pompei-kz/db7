//! Параметры экземпляра базы данных.
//!
//! Хранит абсолютный канонический путь к корню БД и параметры именования файлов.

use std::{
  io,
  path::{Path, PathBuf},
};

use db7_err::p;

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
  /// Асинхронно создаёт параметры БД для существующего каталога со стандартными префиксами.
  #[rustfmt::skip]
  pub async fn new(root: impl AsRef<Path>, file_system: &dyn db7_fs::FileSystem) -> io::Result<Self> {

    let root: PathBuf = Self::absolute_root(root.as_ref(), file_system).await?;
    Ok(Self { root, prefixes: DatabaseFilePrefixes::default() })
  }

  /// Асинхронно создаёт файл метаданных с заданными префиксами.
  #[rustfmt::skip]
  pub async fn create(root: impl AsRef<Path>, prefixes: DatabaseFilePrefixes, file_system: &dyn db7_fs::FileSystem) -> io::Result<Self> {

    let root: PathBuf = Self::absolute_root(root.as_ref(), file_system).await?;
    database_meta::write(&root, file_system, &prefixes).await?;

    Ok(Self { root, prefixes })
  }

  /// Асинхронно открывает параметры БД из существующего файла метаданных.
  #[rustfmt::skip]
  pub async fn open(root: impl AsRef<Path>, file_system: &dyn db7_fs::FileSystem) -> Result<Self, DatabaseOpenError> {

    let root: PathBuf = Self::absolute_root(root.as_ref(), file_system).await.map_err(|error: io::Error| DatabaseOpenError::root(p!(atOGSGmO8Q), error))?;
    let prefixes: DatabaseFilePrefixes = database_meta::read(&root, file_system).await.map_err(|error: io::Error| DatabaseOpenError::metadata(p!(UrT4vEn5Yc), error))?;

    Ok(Self { root, prefixes })
  }

  /// Асинхронно открывает параметры БД или создаёт параметры по умолчанию при отсутствии метаданных.
  #[rustfmt::skip]
  pub async fn open_or_new(root: impl AsRef<Path>, file_system: &dyn db7_fs::FileSystem) -> io::Result<Self> {

    let root: &Path = root.as_ref();
    match Self::open(root, file_system).await {
      Ok(database) => Ok(database),
      Err(DatabaseOpenError::MetadataNotFound(_, _)) => Self::new(root, file_system).await,
      Err(error @ DatabaseOpenError::RootNotFound(_, _)) => Err(error.into()),
      Err(error @ DatabaseOpenError::Other(_, _)) => Err(error.into()),
    }
  }

  /// Возвращает префиксы файлов WAL и транзакций.
  pub fn file_prefixes(&self) -> &DatabaseFilePrefixes {
    &self.prefixes
  }

  #[rustfmt::skip]
  async fn absolute_root(root: &Path, file_system: &dyn db7_fs::FileSystem) -> io::Result<PathBuf> {

    let canonical_root: PathBuf = file_system.canonicalize_directory(root).await.map_err(|error: io::Error| db7_err::with_path(p!(eX9Qp12vRT), error, root))?;
    Self::validate_absolute_root(root, canonical_root)
  }

  #[rustfmt::skip]
  fn validate_absolute_root(root: &Path, canonical_root: PathBuf) -> io::Result<PathBuf> {

    if !canonical_root.is_absolute() {
      return Err(
        db7_err::DbError::new(
          db7_err::ErrorCode::DatabaseRootMustBeAbsolute,
          p!(l1WCLVO8pA),
          "database root must be absolute",
          vec![
            db7_err::ErrorParameter::Path { name: "path", value: canonical_root },
            db7_err::ErrorParameter::Path { name: "requested_path", value: root.to_path_buf() },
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
