//! Подготовка схемы и кортежей для тестов операционной.
//!
//! Кодирует два дескриптора INT(4S) и тело кортежа с двумя целыми числами.

pub(super) fn two_int_columns() -> [u8; 40] {
  let mut schema: [u8; 40] = [0; 40];
  schema[..2].copy_from_slice(&2u16.to_le_bytes());
  schema[2..4].copy_from_slice(&18u16.to_le_bytes());
  for column in schema[4..].as_chunks_mut::<18>().0 {
    column[..2].copy_from_slice(&3u16.to_le_bytes());
    column[2] = 4;
    column[3] = 1;
  }
  schema
}

pub(super) fn int_pair(first: i32, second: i32) -> [u8; 17] {
  let mut body: [u8; 17] = [0; 17];
  body[1..5].copy_from_slice(&4u32.to_le_bytes());
  body[5..9].copy_from_slice(&8u32.to_le_bytes());
  body[9..13].copy_from_slice(&first.to_ne_bytes());
  body[13..17].copy_from_slice(&second.to_ne_bytes());
  body
}
