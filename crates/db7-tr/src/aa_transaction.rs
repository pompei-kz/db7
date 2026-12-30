//! Общие идентификаторы, состояния и параметры транзакций.
//!
//! Различает короткий адрес слота и полный идентификатор, содержащий эпоху выдачи.

use db7_err::{err_invalid_tr_segment, err_transaction_id_outside_rollover_zones, p};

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
    //
    match NonZeroU32::new(value) {
      Some(value) => Some(Self(value)),
      None => None,
    }
  }

  /// Возвращает числовое значение идентификатора.
  pub const fn get(self) -> u32 {
    //
    self.0.get()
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
    //
    (self.get() as u64) * 10 < 3 * RANGE
  }

  /// Проверяет принадлежность верхней зоне диапазона.
  pub const fn is_high(self) -> bool {
    //
    (self.get() as u64) * 10 > 7 * RANGE
  }

  /// Сравнивает хронологию ID в обычном или переходном режиме.
  /// В переходном режиме ID средней зоны считается ошибкой.
  pub fn compare(self, other: Self, overlapping: bool) -> io::Result<Ordering> {
    //
    if overlapping {
      if !(self.is_low() || self.is_high()) || !(other.is_low() || other.is_high()) {
        return Err(err_transaction_id_outside_rollover_zones(p!(T5K9qx3VTv), self.get().into(), other.get().into()));
      }
      if self.is_high() != other.is_high() {
        return Ok(other.is_high().cmp(&self.is_high()));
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
    //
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
    //
    Self { segment_size_bytes: 8192, segment_count_in_file: 100_000_000 }
  }
}

impl TransactionOptions {
  pub(crate) fn validate(self, memory_limit: usize) -> io::Result<()> {
    //
    if self.segment_size_bytes == 0
      || !self.segment_size_bytes.is_multiple_of(4)
      || self.segment_count_in_file == 0
      || self.segment_size_bytes as usize > memory_limit
    {
      let segment_size: u64 = self.segment_size_bytes.into();
      let segments_per_file: u64 = self.segment_count_in_file.into();
      return Err(err_invalid_tr_segment(p!(aqOacZH6uJ), segment_size, segments_per_file, memory_limit as u64));
    }
    Ok(())
  }
}
