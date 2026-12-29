//! Ошибки открытия параметров базы данных.

use crate::{DbError, ErrorCode, PlaceId};
use std::{error::Error, fmt, io};

/// Причина неудачного открытия параметров БД.
#[derive(Debug)]
#[rustfmt::skip]
pub enum DatabaseOpenError {

  /// Корневой каталог БД не найден.
  RootNotFound(PlaceId, io::Error),

  /// Файл метаданных БД не найден.
  MetadataNotFound(PlaceId, io::Error),

  /// Другая ошибка файловой системы или формата метаданных.
  Other(PlaceId, io::Error),
}

impl DatabaseOpenError {
  /// Преобразует ошибку обращения к корневому каталогу БД.
  pub fn root(place_id: PlaceId, error: io::Error) -> Self {
    match error.kind() {
      io::ErrorKind::NotFound => Self::RootNotFound(place_id,
                                                    DbError::with_context(ErrorCode::DatabaseRootNotFound,
                                                                          place_id,
                                                                          "database root not found",
                                                                          error).into_io(io::ErrorKind::NotFound)),
      _ => Self::Other(place_id, error),
    }
  }

  /// Преобразует ошибку чтения метаданных БД.
  pub fn metadata(place_id: PlaceId, error: io::Error) -> Self {
    match error.kind() {
      io::ErrorKind::NotFound => Self::MetadataNotFound(place_id,
                                                        DbError::with_context(ErrorCode::DatabaseMetadataNotFound,
                                                                              place_id,
                                                                              "database metadata not found",
                                                                              error).into_io(io::ErrorKind::NotFound)),
      _ => Self::Other(place_id, error),
    }
  }
}

impl fmt::Display for DatabaseOpenError {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    let (place_id, message, error): (&PlaceId, &str, &io::Error) = match self {
      Self::RootNotFound(place_id, error) => (place_id, "database root not found", error),
      Self::MetadataNotFound(place_id, error) => (place_id, "database metadata not found", error),
      Self::Other(place_id, error) => (place_id, "failed to open database", error),
    };
    if error.get_ref()
            .is_some_and(|source: &(dyn Error + Send + Sync + 'static)| source.is::<DbError>())
    {
      return write!(formatter, "{error}");
    }
    write!(formatter, "{place_id} :: {message}: {error}")
  }
}

impl Error for DatabaseOpenError {
  fn source(&self) -> Option<&(dyn Error + 'static)> {
    match self {
      Self::RootNotFound(_, error) | Self::MetadataNotFound(_, error) | Self::Other(_, error) => Some(error),
    }
  }
}

impl From<DatabaseOpenError> for io::Error {
  fn from(error: DatabaseOpenError) -> Self {
    let kind: io::ErrorKind = match &error {
      DatabaseOpenError::RootNotFound(_, error) | DatabaseOpenError::MetadataNotFound(_, error) | DatabaseOpenError::Other(_, error) => {
        error.kind()
      }
    };
    io::Error::new(kind, error)
  }
}
