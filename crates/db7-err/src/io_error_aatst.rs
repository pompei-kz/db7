//! Проверки сохранения места и исходной ошибки при распространении.

use std::{error::Error, io};

use super::*;

/// Проверяет сохранение первого идентификатора, вида и причины при повторном обёртывании.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn with_place__preserves_original_location_and_cause() {
  let source: io::Error = io::Error::new(io::ErrorKind::NotFound, "missing");

  //
  //
  let first: io::Error = with_place(p!(C4nm8J7zQ2), source);
  let result: io::Error = with_place(p!(r6Vy2M8nK5), first);
  //
  //

  assert_eq!(result.kind(), io::ErrorKind::NotFound);
  assert_eq!(result.to_string(),
             format!("C4nm8J7zQ2 :: [{}] missing", crate::ErrorCode::IoNotFound.number()));
  let located: &(dyn Error + 'static) = result.get_ref()
                                              .unwrap();
  assert_eq!(located.source()
                    .unwrap()
                    .to_string(),
             "missing");
}

/// Проверяет, что исходная ошибка ОС остаётся доступна после добавления идентификатора.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn with_place__retains_os_error_as_source() {
  let original: io::Error = io::Error::from_raw_os_error(2);
  let kind: io::ErrorKind = original.kind();

  //
  //
  let result: io::Error = with_place(p!(tG5dP2nH6A), original);
  //
  //

  assert_eq!(result.kind(), kind);
  let located: &(dyn Error + 'static) = result.get_ref()
                                              .unwrap();
  let source: &io::Error = located.source()
                                  .unwrap()
                                  .downcast_ref::<io::Error>()
                                  .unwrap();
  assert_eq!(source.raw_os_error(), Some(2));
}

/// Проверяет изменение категории с сохранением места, параметра и исходной причины.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn reclassify__preserves_location_parameters_and_source() {
  let source: io::Error = with_parameter(new(p!(X7yZw2H9kQ),
                                             crate::ErrorCode::InvalidDatabaseFilePrefix,
                                             io::ErrorKind::InvalidInput,
                                             "bad prefix"),
                                         crate::ErrorParameter::Text { name: "prefix", value: "bad/".into() });

  //
  //
  let result: io::Error = reclassify(p!(g8Qa7V4vFz),
                                     crate::ErrorCode::InvalidDatabaseMetadata,
                                     io::ErrorKind::InvalidData,
                                     "bad metadata",
                                     source);
  //
  //

  let detail: &crate::DbError = crate::find_db_error(&result).unwrap();
  assert_eq!(detail.code(), crate::ErrorCode::InvalidDatabaseMetadata);
  assert_eq!(detail.place_id()
                   .to_string(),
             "X7yZw2H9kQ");
  assert_eq!(result.kind(), io::ErrorKind::InvalidData);
  assert!(detail.parameters()
                .contains(&crate::ErrorParameter::Text { name: "prefix", value: "bad/".into() }));
  assert!(detail.source()
                .is_some());
}
