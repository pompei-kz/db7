//! Общие типы адреса и транзакционного заголовка кортежа.
//!
//! Задаёт постоянный адрес кортежа и бинарный формат его транзакционного заголовка.

use db7_err::p;

use std::io;

use db7_common::ByteOrder;
use db7_tr::TransactionShortId;

use crate::SegmentIndex;

/// Размер транзакционного заголовка в байтах.
#[expect(non_upper_case_globals, reason = "keeps the type name in the size constant")]
pub(crate) const TupleHeader_SIZE_BYTES: usize = size_of::<TupleHeader_DATA>();

const _: () = assert!(TupleHeader_SIZE_BYTES == 9);
const _: () = assert!(size_of::<Option<TransactionShortId>>() == 4);

/// Адрес кортежа внутри известного набора сегментных файлов.
///
/// Идентификаторы линии данных и набора в ссылке не хранятся и определяются
/// вызывающей стороной или контекстом операции.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub struct TupleRef {

  /// Индекс сегмента внутри набора.
  pub segment_index: SegmentIndex,

  /// Индекс кортежа в сегменте.
  pub tuple_index: usize,
}

/// Флаги транзакционного заголовка.
#[bitfield_struct::bitfield(u8)]
#[derive(PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
pub struct TupleHeader_FLAGS {

  /// Создание зафиксировано и предшествует всем снимкам.
  pub created_by_transaction_id_frozen: bool,

  /// Зарезервированные биты.
  #[bits(7)]
  reserved: u8,
}

/// Поля транзакционного заголовка кортежа.
#[repr(C, packed)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, bytemuck::NoUninit, bytemuck::CheckedBitPattern)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
pub struct TupleHeader_DATA {

  /// Ненулевой короткий ID транзакции, создавшей версию.
  pub created_by_transaction_id: TransactionShortId,

  /// Короткий ID транзакции, сделавшей версию недействительной. При отсутствии хранится ноль.
  pub invalidated_by_transaction_id: Option<TransactionShortId>,

  /// Транзакционные флаги версии.
  pub flags: TupleHeader_FLAGS,
}

impl TupleHeader_DATA {
  /// Создаёт заголовок новой версии.
  pub fn new(creator: TransactionShortId) -> Self {
    //
    Self { created_by_transaction_id: creator, invalidated_by_transaction_id: None, flags: TupleHeader_FLAGS::new() }
  }

  fn convert_byte_order(self, order: ByteOrder) -> Self {
    //
    let Self { created_by_transaction_id, invalidated_by_transaction_id, flags }: Self = self;
    Self {
      created_by_transaction_id: Self::convert_id(created_by_transaction_id, order),
      invalidated_by_transaction_id: invalidated_by_transaction_id.map(|id: TransactionShortId| Self::convert_id(id, order)),
      flags,
    }
  }

  fn convert_id(id: TransactionShortId, order: ByteOrder) -> TransactionShortId {
    //
    TransactionShortId::new(order.convert_u32(id.get())).expect("byte order preserves a nonzero ID")
  }

  pub(crate) fn decode(bytes: &[u8], order: ByteOrder) -> io::Result<Self> {
    //
    let header_bytes: &[u8] = bytes
      .get(..TupleHeader_SIZE_BYTES)
      .ok_or_else(|| err_incomplete_header(p!(LFL5ae4LgP), bytes.len()))?;
    let encoded: Self = bytemuck::checked::try_pod_read_unaligned(header_bytes)
      .map_err(|error: bytemuck::checked::CheckedCastError| err_invalid_header(p!(TYSifsM2Sa), error))?;
    let header: Self = encoded.convert_byte_order(order);
    if header.flags.reserved() != 0 {
      return Err(err_reserved_flags(p!(NLPwtat9W4), header.flags.reserved()));
    }
    Ok(header)
  }

  pub(crate) fn write(self, bytes: &mut [u8], order: ByteOrder) {
    //
    let encoded: Self = self.convert_byte_order(order);
    bytes[..TupleHeader_SIZE_BYTES].copy_from_slice(bytemuck::bytes_of(&encoded));
  }
}

fn err_incomplete_header(place_id: db7_err::PlaceId, actual_size: usize) -> io::Error {
  //
  db7_err::with_parameters(
    invalid(
      place_id,
      db7_err::ErrorCode::IncompleteRowVersionHeader,
      "incomplete row version header",
    ),
    [
      db7_err::ErrorParameter::Unsigned { name: "actual_size", value: actual_size as u64 },
      db7_err::ErrorParameter::Unsigned { name: "expected_size", value: TupleHeader_SIZE_BYTES as u64 },
    ],
  )
}

fn err_invalid_header(place_id: db7_err::PlaceId, error: bytemuck::checked::CheckedCastError) -> io::Error {
  //
  db7_err::with_parameter(
    db7_err::reclassify(
      place_id,
      db7_err::ErrorCode::InvalidRowVersionHeader,
      io::ErrorKind::InvalidData,
      "invalid row version header",
      io::Error::new(io::ErrorKind::InvalidData, error.to_string()),
    ),
    db7_err::ErrorParameter::Unsigned { name: "header_size", value: TupleHeader_SIZE_BYTES as u64 },
  )
}

fn err_reserved_flags(place_id: db7_err::PlaceId, reserved_flags: u8) -> io::Error {
  //
  db7_err::with_parameter(
    invalid(place_id, db7_err::ErrorCode::InvalidRowVersionHeader, "invalid row version header"),
    db7_err::ErrorParameter::Unsigned { name: "reserved_flags", value: reserved_flags.into() },
  )
}

fn invalid(place_id: db7_err::PlaceId, code: db7_err::ErrorCode, message: &'static str) -> io::Error {
  //
  db7_err::new(place_id, code, io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
#[path = "aa_tuple_aatst.rs"]
mod tests;
