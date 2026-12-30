//! Проверки сохранения контекста ошибок WAL.

use std::{error::Error, io, path::PathBuf};

use super::*;
use crate::{ErrorCode, ErrorParameter, find_db_error};

/// Проверяет место, категорию и все координаты ошибки переполнения смещения WAL.
#[test]
fn preserves_wal_file_offset_context() {
  //
  let place_id: PlaceId = PlaceId::new("d7PH4rxA2n");

  //
  //
  let error: io::Error = err_wal_file_offset(place_id, 10, 20, 30, 40, 50);
  //
  //

  let detail: &crate::DbError = find_db_error(&error).unwrap();
  assert_eq!(detail.place_id(), place_id);
  assert_eq!(detail.code(), ErrorCode::WalFileOffsetOverflow);
  assert_eq!(
    detail.parameters(),
    [
      ErrorParameter::Unsigned { name: "segment_index", value: 10 },
      ErrorParameter::Unsigned { name: "record_offset", value: 20 },
      ErrorParameter::Unsigned { name: "file_index", value: 30 },
      ErrorParameter::Unsigned { name: "offset", value: 40 },
      ErrorParameter::Unsigned { name: "segment_size", value: 50 },
    ]
  );
}

/// Проверяет, что ошибка контрольной точки сохраняет исходную причину и параметры.
#[test]
fn preserves_wal_checkpoint_error_source() {
  //
  let place_id: PlaceId = PlaceId::new("e8Qs2ZbL4r");
  let source: io::Error = io::Error::new(io::ErrorKind::PermissionDenied, "denied");
  let root: PathBuf = PathBuf::from("/database");

  //
  //
  let error: io::Error = err_wal_checkpoint_metadata(place_id, source, 7, 9, root.clone());
  //
  //

  let detail: &crate::DbError = find_db_error(&error).unwrap();
  assert_eq!(detail.place_id(), place_id);
  assert_eq!(detail.code(), ErrorCode::IoPermissionDenied);
  assert!(detail.source().is_some());
  assert!(
    detail
      .parameters()
      .contains(&ErrorParameter::Path { name: "database_root", value: root })
  );
  assert!(
    detail
      .parameters()
      .contains(&ErrorParameter::Unsigned { name: "segment_index", value: 7 })
  );
  assert!(
    detail
      .parameters()
      .contains(&ErrorParameter::Unsigned { name: "record_offset", value: 9 })
  );
}
