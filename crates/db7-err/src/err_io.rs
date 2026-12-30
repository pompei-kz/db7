//! Преобразование ошибок ввода-вывода в ошибки DB7.

use crate::{DatabaseOpenError, DbError, ErrorCode, ErrorParameter, PlaceId};
use std::{error::Error, io, path::Path};

/// Добавляет код и место к внешней ошибке, сохраняя её вид и исходную причину.
/// Если ошибка уже содержит место, возвращает её без изменений.
pub fn err_with_place(place_id: PlaceId, error: io::Error) -> io::Error {
  //
  if error
    .get_ref()
    .is_some_and(|source: &(dyn Error + Send + Sync + 'static)| source.is::<DatabaseOpenError>() || source.is::<DbError>())
  {
    return error;
  }
  let kind: io::ErrorKind = error.kind();
  let code: ErrorCode = match kind {
    io::ErrorKind::NotFound => ErrorCode::IoNotFound,
    io::ErrorKind::PermissionDenied => ErrorCode::IoPermissionDenied,
    io::ErrorKind::AlreadyExists => ErrorCode::IoAlreadyExists,
    io::ErrorKind::WouldBlock => ErrorCode::IoWouldBlock,
    io::ErrorKind::UnexpectedEof => ErrorCode::IoUnexpectedEof,
    io::ErrorKind::InvalidInput => ErrorCode::IoInvalidInput,
    io::ErrorKind::InvalidData => ErrorCode::IoInvalidData,
    io::ErrorKind::Unsupported => ErrorCode::IoUnsupported,
    _ => ErrorCode::ExternalIo,
  };
  DbError::err_with_source(code, place_id, Box::new(error)).into_io(kind)
}

/// Добавляет именованный параметр к ошибке DB7, сохраняя её код, место и причину.
pub fn with_parameter(mut error: io::Error, parameter: ErrorParameter) -> io::Error {
  //
  if let Some(source) = error.get_mut() {
    if let Some(detail) = source.downcast_mut::<DbError>() {
      detail.add_parameter(parameter);
    } else if let Some(database_error) = source.downcast_mut::<DatabaseOpenError>() {
      let inner: &mut io::Error = match database_error {
        DatabaseOpenError::RootNotFound(_, inner) | DatabaseOpenError::MetadataNotFound(_, inner) | DatabaseOpenError::Other(_, inner) => {
          inner
        }
      };
      if let Some(detail) = inner
        .get_mut()
        .and_then(|source: &mut (dyn Error + Send + Sync + 'static)| source.downcast_mut::<DbError>())
      {
        detail.add_parameter(parameter);
      }
    }
  }
  error
}

/// Добавляет несколько именованных параметров к ошибке DB7.
pub fn with_parameters(error: io::Error, parameters: impl IntoIterator<Item = ErrorParameter>) -> io::Error {
  //
  parameters
    .into_iter()
    .fold(error, |error: io::Error, parameter: ErrorParameter| with_parameter(error, parameter))
}

/// Добавляет место и путь к ошибке файловой операции.
pub fn err_with_path(place_id: PlaceId, error: io::Error, path: &Path) -> io::Error {
  //
  with_parameter(err_with_place(place_id, error), ErrorParameter::Path { name: "path", value: path.to_path_buf() })
}

/// Добавляет описание операции к ошибке внешнего вызова.
pub fn err_with_operation(place_id: PlaceId, error: io::Error, operation: &str) -> io::Error {
  //
  with_parameter(err_with_place(place_id, error), ErrorParameter::Text { name: "operation", value: operation.to_owned() })
}

/// Меняет категорию и вид ошибки, сохраняя исходное место, параметры и цепочку причин.
pub fn err_reclassify(place_id: PlaceId, code: ErrorCode, kind: io::ErrorKind, message: &'static str, error: io::Error) -> io::Error {
  //
  DbError::err_with_context(code, place_id, message, error).into_io(kind)
}

/// Создаёт ошибку заданной категории и вида с указанием места.
pub fn err_new(place_id: PlaceId, code: ErrorCode, kind: io::ErrorKind, message: impl Into<Box<dyn Error + Send + Sync>>) -> io::Error {
  //
  DbError::err_with_source(code, place_id, message.into()).into_io(kind)
}

/// Создаёт ошибку заданной категории и вида `Other` с указанием места.
pub fn err_other(place_id: PlaceId, code: ErrorCode, message: impl Into<Box<dyn Error + Send + Sync>>) -> io::Error {
  //
  err_new(place_id, code, io::ErrorKind::Other, message)
}

#[cfg(test)]
#[path = "err_io_aatst.rs"]
mod tests;
