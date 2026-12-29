//! Порядок байтов многобайтовых целых чисел.
//!
//! Закрепляет общие коды форматов и преобразования чисел для обоих порядков байтов.

/// Порядок байтов числовых полей журнала.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
#[rustfmt::skip]
pub enum ByteOrder {

  /// Младший байт первым.
  LittleEndian = 0,

  /// Старший байт первым.
  BigEndian = 1,
}

impl ByteOrder {
  /// Порядок байтов текущей платформы.
  pub const NATIVE: Self = if cfg!(target_endian = "little") {
    Self::LittleEndian
  } else {
    Self::BigEndian
  };

  /// Преобразует сохранённый код в порядок байтов. Неизвестный код возвращает `None`.
  pub const fn from_code(code: u8) -> Option<Self> {
    //
    match code {
      0 => Some(Self::LittleEndian),
      1 => Some(Self::BigEndian),
      _ => None,
    }
  }

  /// Преобразует `u16` между порядком платформы и выбранным порядком.
  pub fn convert_u16(self, value: u16) -> u16 {
    //
    if self == Self::NATIVE { value } else { value.swap_bytes() }
  }

  /// Преобразует `u32` между порядком платформы и выбранным порядком.
  pub fn convert_u32(self, value: u32) -> u32 {
    //
    if self == Self::NATIVE { value } else { value.swap_bytes() }
  }

  /// Преобразует `u64` между порядком платформы и выбранным порядком.
  pub fn convert_u64(self, value: u64) -> u64 {
    //
    if self == Self::NATIVE { value } else { value.swap_bytes() }
  }

  /// Преобразует `i32` между порядком платформы и выбранным порядком.
  pub fn convert_i32(self, value: i32) -> i32 {
    //
    if self == Self::NATIVE { value } else { value.swap_bytes() }
  }

  /// Записывает младшие байты числа в буфер в выбранном порядке.
  /// Вызывает панику, если длина буфера больше восьми байт.
  pub fn put(self, target: &mut [u8], value: u64) {
    //
    let width: usize = target.len();
    match self {
      Self::LittleEndian => target.copy_from_slice(&value.to_le_bytes()[..width]),
      Self::BigEndian => target.copy_from_slice(&value.to_be_bytes()[8 - width..]),
    }
  }

  /// Читает целое без знака, дополняя отсутствующие старшие байты нулями.
  /// Вызывает панику, если длина входа больше восьми байт.
  pub fn read(self, source: &[u8]) -> u64 {
    //
    let mut bytes: [u8; 8] = [0; 8];
    match self {
      Self::LittleEndian => {
        bytes[..source.len()].copy_from_slice(source);
        u64::from_le_bytes(bytes)
      }
      Self::BigEndian => {
        bytes[8 - source.len()..].copy_from_slice(source);
        u64::from_be_bytes(bytes)
      }
    }
  }
}
