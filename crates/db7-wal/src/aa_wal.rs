//! Общие типы предварительного журнала.
//!
//! Определяет ссылки на записи, параметры двоичного формата и демонстрационный тип записи.

use db7_err::{err_invalid_wal_record_length, err_invalid_wal_segment, err_unknown_wal_record_type, err_wal_segment_index_overflow, p};

use std::io;

use db7_common::ByteOrder;

pub(crate) const HEADER_BYTES: usize = size_of::<WalRecordHeader_DATA>();
const _: () = assert!(HEADER_BYTES == 6);
const _: () = assert!(size_of::<WalRecordRef_DATA>() == 12);

/// Параметры создаваемого журнала. После создания журнала они фиксированы.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub struct WalOptions {

  /// Порядок байтов числовых полей.
  pub byte_order: ByteOrder,

  /// Размер сегмента в байтах.
  pub segment_size_bytes: u32,

  /// Число сегментов в одном файле.
  pub segment_count_on_file: u32,
}

impl Default for WalOptions {
  fn default() -> Self {
    //
    Self { byte_order: ByteOrder::NATIVE, segment_size_bytes: 8192, segment_count_on_file: 131_072 }
  }
}

impl WalOptions {
  pub(crate) fn validate(self, memory_limit: usize) -> io::Result<()> {
    //
    if self.segment_size_bytes < HEADER_BYTES as u32 || self.segment_size_bytes as usize > memory_limit || self.segment_count_on_file == 0 {
      let segment_size: u64 = self.segment_size_bytes.into();
      let segments_per_file: u64 = self.segment_count_on_file.into();
      return Err(err_invalid_wal_segment(p!(RWg5BeJOTq), segment_size, segments_per_file, memory_limit as u64));
    }
    Ok(())
  }
}

/// Ссылка WALRR на начало записи либо на позицию следующей записи в конце журнала.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C, packed)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
pub struct WalRecordRef_DATA {

  /// Индекс сегмента в журнале.
  pub segment_index: u64,

  /// Смещение от начала сегмента в байтах.
  pub offset_in_segment: u32,
}

impl WalRecordRef_DATA {
  pub(crate) fn convert(self, order: ByteOrder) -> Self {
    //
    let Self { segment_index, offset_in_segment }: Self = self;
    Self { segment_index: order.convert_u64(segment_index), offset_in_segment: order.convert_u32(offset_in_segment) }
  }

  pub(crate) fn advance(self, count: usize, size: u32) -> io::Result<Self> {
    //
    let offset: u64 = u64::from(self.offset_in_segment) + count as u64;
    let size: u64 = u64::from(size);
    Ok(Self {
      segment_index: self.segment_index.checked_add(offset / size).ok_or_else(|| {
        err_wal_segment_index_overflow(p!(DPwsZwuDD4), self.segment_index, self.offset_in_segment.into(), count as u64, size)
      })?,
      offset_in_segment: (offset % size) as u32,
    })
  }
}

/// Подтверждённые метаданные предварительного журнала.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub struct WalMeta {

  /// Фиксированные параметры журнала.
  pub options: WalOptions,

  /// Позиция, с которой требуется начать повтор.
  pub redo: WalRecordRef_DATA,

  /// Граница подтверждённых записей. Эта позиция исключается при чтении.
  pub durable_end: WalRecordRef_DATA,

  /// Номер поколения сохранённой копии метаданных.
  pub generation: u64,
}

/// Запись предварительного журнала.
#[derive(Clone, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub enum WalRecord {

  /// Демонстрационная запись с произвольной полезной нагрузкой.
  DemoBytes(Vec<u8>),
}

/// Заголовок записи предварительного журнала.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
pub(crate) struct WalRecordHeader_DATA {

  /// Размер заголовка и тела в байтах.
  pub(crate) length_bytes: u32,

  /// Код типа записи.
  pub(crate) record_type: u16,
}

impl WalRecordHeader_DATA {
  fn convert(self, order: ByteOrder) -> Self {
    //
    let Self { length_bytes, record_type }: Self = self;
    Self { length_bytes: order.convert_u32(length_bytes), record_type: order.convert_u16(record_type) }
  }

  pub(crate) fn encode(&self, order: ByteOrder) -> [u8; HEADER_BYTES] {
    //
    bytemuck::cast(self.convert(order))
  }

  pub(crate) fn decode(bytes: [u8; HEADER_BYTES], order: ByteOrder, size: u32) -> io::Result<Self> {
    //
    let encoded: Self = bytemuck::cast(bytes);
    let Self { length_bytes, record_type }: Self = encoded.convert(order);
    if !(HEADER_BYTES as u32..=size).contains(&length_bytes) {
      return Err(err_invalid_wal_record_length(p!(pWxBlSSbMz), length_bytes.into(), size.into()));
    }
    if record_type != 1 {
      return Err(err_unknown_wal_record_type(p!(PKtX745Aoq), record_type.into()));
    }
    Ok(Self { length_bytes, record_type })
  }
}
