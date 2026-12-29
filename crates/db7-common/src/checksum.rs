//! Контрольная сумма для двоичных метаданных.
//!
//! Реализует CRC-32 с отражённым полиномом 0xEDB88320.

/// Вычисляет CRC-32 для переданной последовательности байтов.
pub fn crc32(bytes: &[u8]) -> u32 {
  //
  let mut crc: u32 = u32::MAX;
  for &byte in bytes {
    crc ^= u32::from(byte);
    for _ in 0..8 {
      crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
    }
  }
  !crc
}
