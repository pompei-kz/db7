//! Проверки кодирования схемы и тела кортежа.
//!
//! Сверяет двоичное представление с форматом физической таблицы.

use super::*;

/// Проверяет заголовок схемы и два одинаковых дескриптора знаковых чисел.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn encode__writes_schema_header_and_int_descriptors() -> io::Result<()> {
  let schema: TableSchema<'_> = TableSchema::new(&[ColumnType::Int32; 2]);

  //
  //
  let bytes: Vec<u8> = schema.encode()?;
  //
  //

  let descriptor: [u8; 18] = [3, 0, 4, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
  assert_eq!(&bytes[..4], &[2, 0, 18, 0]);
  assert_eq!(&bytes[4..], &[descriptor, descriptor].concat());
  Ok(())
}

/// Проверяет карту NULL, накопительные смещения и порядок байтов значений.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn encode_tuple_body__writes_null_bitmap_and_values_in_line_byte_order() -> io::Result<()> {
  let schema: TableSchema<'_> = TableSchema::new(&[ColumnType::Int32; 2]);
  let values: [ColumnValue; 2] = [ColumnValue::Null, ColumnValue::Int32(-2)];

  //
  //
  let little: Vec<u8> = schema.encode_tuple_body(ByteOrder::LittleEndian, &values)?;
  let big: Vec<u8> = schema.encode_tuple_body(ByteOrder::BigEndian, &values)?;
  let wrong_count: io::Result<Vec<u8>> = schema.encode_tuple_body(ByteOrder::LittleEndian, &values[..1]);
  //
  //

  assert_eq!(little, [1, 2, 0, 0, 0, 0, 4, 0, 0, 0, 0xfe, 0xff, 0xff, 0xff]);
  assert_eq!(big, [1, 2, 0, 0, 0, 0, 4, 0, 0, 0, 0xff, 0xff, 0xff, 0xfe]);

  assert_eq!(wrong_count.unwrap_err()
                        .kind(),
             io::ErrorKind::InvalidInput);
  Ok(())
}

/// Проверяет чтение значений и отказ при усечении или выходе смещения за границы кортежа.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn decode_tuple_body__rejects_inconsistent_offsets() -> io::Result<()> {
  let schema: TableSchema<'_> = TableSchema::new(&[ColumnType::Int32; 2]);
  let bytes: [u8; 14] = [1, 2, 0, 0, 0, 0, 4, 0, 0, 0, 0xff, 0xff, 0xff, 0xfe];
  let mut broken: [u8; 14] = bytes;
  broken[6] = 8;

  //
  //
  let values: Vec<ColumnValue> = schema.decode_tuple_body(ByteOrder::BigEndian, &bytes)?;
  let short: io::Result<Vec<ColumnValue>> = schema.decode_tuple_body(ByteOrder::BigEndian, &bytes[..13]);
  let wrong_offset: io::Result<Vec<ColumnValue>> = schema.decode_tuple_body(ByteOrder::BigEndian, &broken);
  //
  //

  assert_eq!(values, [ColumnValue::Null, ColumnValue::Int32(-2)]);

  assert_eq!(short.unwrap_err()
                  .kind(),
             io::ErrorKind::InvalidData);
  assert_eq!(wrong_offset.unwrap_err()
                         .kind(),
             io::ErrorKind::InvalidData);
  Ok(())
}
