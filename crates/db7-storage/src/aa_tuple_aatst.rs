//! Проверки упакованного транзакционного заголовка.
//!
//! Сверяют 9-байтовую раскладку в обоих порядках и проверяют ошибочные представления.

use super::*;

/// Проверяет запись обоих ID и флагов в обоих порядках байтов и чтение из смещённого среза.
#[test]
fn converts_header_in_both_byte_orders() -> io::Result<()> {
  //
  let mut header: TupleHeader_DATA = TupleHeader_DATA::new(TransactionShortId::new(0x0102_0304).unwrap());
  header.invalidated_by_transaction_id = TransactionShortId::new(0x1112_1314);
  header.flags.set_created_by_transaction_id_frozen(true);
  let mut little: [u8; 10] = [0; 10];
  let mut big: [u8; 10] = [0; 10];

  //
  //
  header.write(&mut little[1..], ByteOrder::LittleEndian);
  header.write(&mut big[1..], ByteOrder::BigEndian);
  let little_read: TupleHeader_DATA = TupleHeader_DATA::decode(&little[1..], ByteOrder::LittleEndian)?;
  let big_read: TupleHeader_DATA = TupleHeader_DATA::decode(&big[1..], ByteOrder::BigEndian)?;
  //
  //

  assert_eq!(TupleHeader_SIZE_BYTES, 9);
  assert_eq!(&little[1..], &[4, 3, 2, 1, 0x14, 0x13, 0x12, 0x11, 1]);
  assert_eq!(&big[1..], &[1, 2, 3, 4, 0x11, 0x12, 0x13, 0x14, 1]);

  assert_eq!(little_read, header);
  assert_eq!(big_read, header);
  Ok(())
}

/// Проверяет чтение ID 1 и отказ при отсутствии создателя, усечении или ненулевом резерве.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn decode__accepts_one_and_rejects_invalid_header() -> io::Result<()> {
  //
  let valid: [u8; 9] = [1, 0, 0, 0, 1, 0, 0, 0, 0];
  let no_invalidator: [u8; 9] = [1, 0, 0, 0, 0, 0, 0, 0, 0];
  let absent: [u8; 9] = [0; 9];
  let mut reserved: [u8; 9] = valid;
  reserved[8] = 0b10;

  //
  //
  let header: TupleHeader_DATA = TupleHeader_DATA::decode(&valid, ByteOrder::LittleEndian)?;
  let live: TupleHeader_DATA = TupleHeader_DATA::decode(&no_invalidator, ByteOrder::LittleEndian)?;
  let missing: io::Error = TupleHeader_DATA::decode(&absent, ByteOrder::LittleEndian).unwrap_err();
  let flags: io::Error = TupleHeader_DATA::decode(&reserved, ByteOrder::LittleEndian).unwrap_err();
  let short: io::Error = TupleHeader_DATA::decode(&valid[..8], ByteOrder::LittleEndian).unwrap_err();
  //
  //

  let creator: TransactionShortId = header.created_by_transaction_id;
  let deleter: Option<TransactionShortId> = header.invalidated_by_transaction_id;
  assert_eq!(creator.get(), 1);
  assert_eq!(deleter, TransactionShortId::new(1));
  let live_invalidator: Option<TransactionShortId> = live.invalidated_by_transaction_id;
  assert_eq!(live_invalidator, None);

  assert_eq!(missing.kind(), io::ErrorKind::InvalidData);
  assert_eq!(flags.kind(), io::ErrorKind::InvalidData);
  assert_eq!(short.kind(), io::ErrorKind::InvalidData);

  let short_detail: &db7_err::DbError = db7_err::find_db_error(&short).unwrap();
  assert_eq!(short_detail.code(), db7_err::ErrorCode::IncompleteRowVersionHeader);
  assert_eq!(short_detail.place_id(), db7_err::PlaceId::new("LFL5ae4LgP"));
  assert!(
    short_detail
      .parameters()
      .contains(&db7_err::ErrorParameter::Unsigned { name: "actual_size", value: 8 })
  );
  assert!(
    short_detail
      .parameters()
      .contains(&db7_err::ErrorParameter::Unsigned { name: "expected_size", value: 9 })
  );

  let flags_detail: &db7_err::DbError = db7_err::find_db_error(&flags).unwrap();
  assert_eq!(flags_detail.code(), db7_err::ErrorCode::InvalidRowVersionHeader);
  assert_eq!(flags_detail.place_id(), db7_err::PlaceId::new("NLPwtat9W4"));
  assert!(
    flags_detail
      .parameters()
      .contains(&db7_err::ErrorParameter::Unsigned { name: "reserved_flags", value: 1 })
  );
  Ok(())
}
