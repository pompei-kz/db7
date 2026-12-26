//! Общие идентификаторы, состояния и параметры транзакций.
//!
//! Различает короткий адрес слота и полный идентификатор, содержащий эпоху выдачи.

use std::io;

/// Короткий идентификатор транзакции, допустимый в диапазоне 2..=u32::MAX.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct TransactionShortId(u32);

impl TransactionShortId {
  /// Создаёт короткий идентификатор. Значения 0 и 1 зарезервированы.
  pub const fn new(value: u32) -> Option<Self> {
    if value >= 2 { Some(Self(value)) } else { None }
  }

  /// Возвращает числовое значение идентификатора.
  pub const fn get(self) -> u32 {
    self.0
  }
}

/// Полный идентификатор. Сравнивается сначала по эпохе, затем по короткому идентификатору.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(C)]
pub struct TransactionFullId {
  /// Эпоха, в которой выдан идентификатор.
  pub epoch: u32,

  /// Идентификатор внутри эпохи.
  pub short_id: TransactionShortId,
}

/// Состояние транзакции, занимающее два бита в файле состояний.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
#[rustfmt::skip]
pub enum TransactionState {

  /// Активна.
  InProgress = 0b00,

  /// Зафиксирована.
  Committed = 0b01,

  /// Отменена.
  Aborted = 0b10,

  /// Подтранзакция условно зафиксирована.
  SubCommitted = 0b11,
}

impl TransactionState {
  pub(crate) fn from_bits(bits: u8) -> Self {
    match bits & 0b11 {
      0 => Self::InProgress,
      1 => Self::Committed,
      2 => Self::Aborted,
      _ => Self::SubCommitted,
    }
  }
}

/// Размеры сегментов и сегментных файлов для обоих наборов.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransactionOptions {
  /// Размер сегмента в байтах, кратный четырём.
  pub segment_size_bytes: u32,

  /// Число сегментов в одном файле.
  pub segment_count_in_file: u32,
}

impl Default for TransactionOptions {
  fn default() -> Self {
    Self {
      segment_size_bytes: 8192,
      segment_count_in_file: 100_000_000,
    }
  }
}

impl TransactionOptions {
  pub(crate) fn validate(self, memory_limit: usize) -> io::Result<()> {
    if self.segment_size_bytes == 0
      || !self.segment_size_bytes.is_multiple_of(4)
      || self.segment_count_in_file == 0
      || self.segment_size_bytes as usize > memory_limit
    {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid transaction segment geometry"));
    }
    Ok(())
  }
}
