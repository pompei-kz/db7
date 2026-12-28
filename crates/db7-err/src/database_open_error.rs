//! Ошибки открытия параметров базы данных.

use std::{error::Error, fmt, io};

/// Причина неудачного открытия параметров БД.
#[derive(Debug)]
#[rustfmt::skip]
pub enum DatabaseOpenError {

  /// Корневой каталог БД не найден.
  RootNotFound(io::Error),

  /// Файл метаданных БД не найден.
  MetadataNotFound(io::Error),

  /// Другая ошибка файловой системы или формата метаданных.
  Other(io::Error),
}

impl DatabaseOpenError {
  /// Преобразует ошибку обращения к корневому каталогу БД.
  pub fn root(error: io::Error) -> Self {
    match error.kind() {
      io::ErrorKind::NotFound => Self::RootNotFound(error),
      _ => Self::Other(error),
    }
  }

  /// Преобразует ошибку чтения метаданных БД.
  pub fn metadata(error: io::Error) -> Self {
    match error.kind() {
      io::ErrorKind::NotFound => Self::MetadataNotFound(error),
      _ => Self::Other(error),
    }
  }
}

impl fmt::Display for DatabaseOpenError {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::RootNotFound(error) => write!(formatter, "database root not found: {error}"),
      Self::MetadataNotFound(error) => write!(formatter, "database metadata not found: {error}"),
      Self::Other(error) => write!(formatter, "failed to open database: {error}"),
    }
  }
}

impl Error for DatabaseOpenError {
  fn source(&self) -> Option<&(dyn Error + 'static)> {
    match self {
      Self::RootNotFound(error) | Self::MetadataNotFound(error) | Self::Other(error) => Some(error),
    }
  }
}

impl From<DatabaseOpenError> for io::Error {
  fn from(error: DatabaseOpenError) -> Self {
    let kind: io::ErrorKind = match &error {
      DatabaseOpenError::RootNotFound(error) | DatabaseOpenError::MetadataNotFound(error) | DatabaseOpenError::Other(error) => error.kind(),
    };
    io::Error::new(kind, error)
  }
}
