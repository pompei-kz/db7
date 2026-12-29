//! Общие идентификаторы, состояния и параметры транзакций.
//!
//! Различает короткий адрес слота и полный идентификатор, содержащий эпоху выдачи.

use db7_err::p;

use std::{cmp::Ordering, io, num::NonZeroU32};

/// Короткий идентификатор транзакции, допустимый в диапазоне 1..=u32::MAX.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, bytemuck::NoUninit, bytemuck::CheckedBitPattern)]
#[repr(transparent)]
#[rustfmt::skip]
pub struct TransactionShortId(

  NonZeroU32,
);

impl TransactionShortId {
  /// Создаёт короткий идентификатор. Ноль зарезервирован.
  pub const fn new(value: u32) -> Option<Self> {
    match NonZeroU32::new(value) {
      Some(value) => Some(Self(value)),
      None => None,
    }
  }

  /// Возвращает числовое значение идентификатора.
  pub const fn get(self) -> u32 {
    self.0
        .get()
  }
}

// SAFETY: Option сохраняет гарантированную раскладку NonZeroU32 благодаря repr(transparent).
// Нулевой шаблон обозначает None.
unsafe impl bytemuck::ZeroableInOption for TransactionShortId {}

// SAFETY: Все остальные шаблоны Option<NonZeroU32> обозначают допустимые короткие ID.
unsafe impl bytemuck::PodInOption for TransactionShortId {}

const RANGE: u64 = 1 << 32;

impl TransactionShortId {
  /// Проверяет принадлежность нижней зоне диапазона.
  pub const fn is_low(self) -> bool {
    (self.get() as u64) * 10 < 3 * RANGE
  }

  /// Проверяет принадлежность верхней зоне диапазона.
  pub const fn is_high(self) -> bool {
    (self.get() as u64) * 10 > 7 * RANGE
  }

  /// Сравнивает хронологию ID в обычном или переходном режиме.
  /// В переходном режиме ID средней зоны считается ошибкой.
  pub fn compare(self, other: Self, overlapping: bool) -> io::Result<Ordering> {
    if overlapping {
      if !(self.is_low() || self.is_high()) || !(other.is_low() || other.is_high()) {
        return Err(db7_err::with_parameters(db7_err::new(p!(T5K9qx3VTv),
                                                         db7_err::ErrorCode::TransactionIdOutsideRolloverZones,
                                                         io::ErrorKind::InvalidData,
                                                         "transaction ID outside rollover zones"),
                                            [db7_err::ErrorParameter::Unsigned { name: "transaction_id",
                                                                                 value: self.get()
                                                                                            .into() },
                                             db7_err::ErrorParameter::Unsigned { name: "other_transaction_id",
                                                                                 value: other.get()
                                                                                             .into() }]));
      }
      if self.is_high() != other.is_high() {
        return Ok(other.is_high()
                       .cmp(&self.is_high()));
      }
    }
    Ok(self.cmp(&other))
  }
}

/// Полный идентификатор. Сравнивается сначала по эпохе, затем по короткому идентификатору.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(C)]
#[rustfmt::skip]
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
#[rustfmt::skip]
pub struct TransactionOptions {

  /// Размер сегмента в байтах, кратный четырём.
  pub segment_size_bytes: u32,

  /// Число сегментов в одном файле.
  pub segment_count_in_file: u32,
}

impl Default for TransactionOptions {
  fn default() -> Self {
    Self { segment_size_bytes: 8192, segment_count_in_file: 100_000_000 }
  }
}

impl TransactionOptions {
  pub(crate) fn validate(self, memory_limit: usize) -> io::Result<()> {
    if self.segment_size_bytes == 0
       || !self.segment_size_bytes
               .is_multiple_of(4)
       || self.segment_count_in_file == 0
       || self.segment_size_bytes as usize > memory_limit
    {
      return Err(db7_err::with_parameters(db7_err::new(p!(aqOacZH6uJ),
                                                       db7_err::ErrorCode::InvalidTransactionSegmentGeometry,
                                                       io::ErrorKind::InvalidInput,
                                                       "invalid transaction segment geometry"),
                                          [db7_err::ErrorParameter::Unsigned { name: "segment_size",
                                                                               value: self.segment_size_bytes
                                                                                          .into() },
                                           db7_err::ErrorParameter::Unsigned { name: "segments_per_file",
                                                                               value: self.segment_count_in_file
                                                                                          .into() },
                                           db7_err::ErrorParameter::Unsigned { name: "memory_limit", value: memory_limit as u64 }]));
    }
    Ok(())
  }
}
