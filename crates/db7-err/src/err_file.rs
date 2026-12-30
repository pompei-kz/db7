//! Ошибки файловых операций с указанием пути, смещения и размера.

use std::{io, path::Path};

use crate::{ErrorParameter, PlaceId, err_with_path, with_parameters};

/// Преобразует ошибку файловой операции, добавляя путь, смещение и размер.
pub fn err_file_io(place_id: PlaceId, error: io::Error, path: &Path, offset: u64, size: usize) -> io::Error {
  //
  with_parameters(
    err_with_path(place_id, error, path),
    [
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "size", value: size as u64 },
    ],
  )
}
