//! Проверки диагностических параметров повреждённых сегментов.

use std::io;

use super::*;

/// Проверяет фактический и требуемый размеры при усечённом сегменте.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn decode__reports_sizes_for_short_segment() {
  let bytes: [u8; 4] = [0; 4];
  let header_size: usize = 11;

  //
  //
  let error: io::Error = Segment::decode(&bytes, header_size, false).err()
                                                                    .unwrap();
  //
  //

  let detail: &db7_err::DbError = db7_err::find_db_error(&error).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::ShortSegment);
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Unsigned { name: "actual_size", value: 4 }));
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Unsigned { name: "required_size", value: 11 }));
}

/// Проверяет смещение и значение ненулевого байта в резерве заголовка.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn decode__reports_nonzero_reserved_byte() {
  let mut bytes: [u8; 12] = [0; 12];
  bytes[1..9].copy_from_slice(&NO_SEGMENT.to_le_bytes());
  bytes[9] = 7;

  //
  //
  let error: io::Error = SegmentHeader_DATA::decode(&bytes, 2).err()
                                                              .unwrap();
  //
  //

  let detail: &db7_err::DbError = db7_err::find_db_error(&error).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::InvalidSegmentHeaderReserve);
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Unsigned { name: "offset", value: 9 }));
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Unsigned { name: "value", value: 7 }));
}
