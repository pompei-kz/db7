//! Проверки упакованного транзакционного заголовка.
//!
//! Сверяют 9-байтовую раскладку в обоих порядках и проверяют ошибочные представления.

use super::*;

/// Проверяет запись обоих ID и флагов в обоих порядках байтов и чтение из смещённого среза.
#[test]
fn converts_header_in_both_byte_orders() -> io::Result<()> {
  //
  let mut header: RowVersionHeader_DATA = RowVersionHeader_DATA::new(TransactionShortId::new(0x0102_0304).unwrap());
  header.invalidated_by_transaction_id = TransactionShortId::new(0x1112_1314);
  header.flags.set_created_by_transaction_id_frozen(true);
  let mut little: [u8; 10] = [0; 10];
  let mut big: [u8; 10] = [0; 10];

  //
  //
  header.write(&mut little[1..], ByteOrder::LittleEndian);
  header.write(&mut big[1..], ByteOrder::BigEndian);
  let little_read: RowVersionHeader_DATA = RowVersionHeader_DATA::decode(&little[1..], ByteOrder::LittleEndian)?;
  let big_read: RowVersionHeader_DATA = RowVersionHeader_DATA::decode(&big[1..], ByteOrder::BigEndian)?;
  //
  //

  assert_eq!(RowVersionHeader_SIZE_BYTES, 9);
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
  let header: RowVersionHeader_DATA = RowVersionHeader_DATA::decode(&valid, ByteOrder::LittleEndian)?;
  let live: RowVersionHeader_DATA = RowVersionHeader_DATA::decode(&no_invalidator, ByteOrder::LittleEndian)?;
  let missing: io::Error = RowVersionHeader_DATA::decode(&absent, ByteOrder::LittleEndian).unwrap_err();
  let flags: io::Error = RowVersionHeader_DATA::decode(&reserved, ByteOrder::LittleEndian).unwrap_err();
  let short: io::Error = RowVersionHeader_DATA::decode(&valid[..8], ByteOrder::LittleEndian).unwrap_err();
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
  Ok(())
}
