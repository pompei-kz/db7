//! Общие типы версий строк физической таблицы.
//!
//! Задаёт постоянный адрес кортежа и бинарный формат его транзакционного заголовка.

use db7_err::p;

use std::io;

use db7_common::ByteOrder;
use db7_tr::TransactionShortId;

use crate::{DataLineId, SegmentIndex};

/// Размер транзакционного заголовка в байтах.
#[expect(non_upper_case_globals, reason = "keeps the type name in the size constant")]
pub(crate) const RowVersionHeader_SIZE_BYTES: usize = size_of::<RowVersionHeader_DATA>();

const _: () = assert!(RowVersionHeader_SIZE_BYTES == 9);
const _: () = assert!(size_of::<Option<TransactionShortId>>() == 4);

/// Адрес версии строки в наборе DATA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub struct RowVersionRef {

  /// Идентификатор линии физической таблицы.
  pub data_line_id: DataLineId,

  /// Индекс сегмента в наборе DATA.
  pub segment: SegmentIndex,

  /// Индекс кортежа в сегменте.
  pub tuple_index: usize,
}

/// Флаги транзакционного заголовка.
#[bitfield_struct::bitfield(u8)]
#[derive(PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
pub struct RowVersion_FLAGS {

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
pub struct RowVersionHeader_DATA {

  /// Ненулевой короткий ID транзакции, создавшей версию.
  pub created_by_transaction_id: TransactionShortId,

  /// Короткий ID транзакции, сделавшей версию недействительной. При отсутствии хранится ноль.
  pub invalidated_by_transaction_id: Option<TransactionShortId>,

  /// Транзакционные флаги версии.
  pub flags: RowVersion_FLAGS,
}

impl RowVersionHeader_DATA {
  /// Создаёт заголовок новой версии.
  pub fn new(creator: TransactionShortId) -> Self {
    Self { created_by_transaction_id: creator, invalidated_by_transaction_id: None, flags: RowVersion_FLAGS::new() }
  }

  fn convert_byte_order(self, order: ByteOrder) -> Self {
    let Self { created_by_transaction_id, invalidated_by_transaction_id, flags }: Self = self;
    Self { created_by_transaction_id: Self::convert_id(created_by_transaction_id, order),
           invalidated_by_transaction_id: invalidated_by_transaction_id.map(|id: TransactionShortId| Self::convert_id(id, order)),
           flags }
  }

  fn convert_id(id: TransactionShortId, order: ByteOrder) -> TransactionShortId {
    TransactionShortId::new(order.convert_u32(id.get())).expect("byte order preserves a nonzero ID")
  }

  pub(crate) fn decode(bytes: &[u8], order: ByteOrder) -> io::Result<Self> {
    let encoded: Self = bytemuck::checked::try_pod_read_unaligned(
                                                                  bytes.get(..RowVersionHeader_SIZE_BYTES)
                                                                       .ok_or_else(|| {
                                                                         db7_err::with_parameters(
        invalid(
          p!(LFL5ae4LgP),
          db7_err::ErrorCode::IncompleteRowVersionHeader,
          "incomplete row version header",
        ),
        [
          db7_err::ErrorParameter::Unsigned { name: "actual_size", value: bytes.len() as u64 },
          db7_err::ErrorParameter::Unsigned { name: "expected_size", value: RowVersionHeader_SIZE_BYTES as u64 },
        ],
      )
                                                                       })?,
    ).map_err(|error: bytemuck::checked::CheckedCastError| {
                          db7_err::with_parameter(db7_err::reclassify(p!(TYSifsM2Sa),
                                                                      db7_err::ErrorCode::InvalidRowVersionHeader,
                                                                      io::ErrorKind::InvalidData,
                                                                      "invalid row version header",
                                                                      io::Error::new(io::ErrorKind::InvalidData, error.to_string())),
                                                  db7_err::ErrorParameter::Unsigned { name: "header_size",
                                                                                      value: RowVersionHeader_SIZE_BYTES as u64 })
                        })?;
    let header: Self = encoded.convert_byte_order(order);
    if header.flags
             .reserved()
       != 0
    {
      return Err(db7_err::with_parameter(invalid(p!(NLPwtat9W4),
                                                 db7_err::ErrorCode::InvalidRowVersionHeader,
                                                 "invalid row version header"),
                                         db7_err::ErrorParameter::Unsigned { name: "reserved_flags",
                                                                             value: header.flags
                                                                                          .reserved()
                                                                                          .into() }));
    }
    Ok(header)
  }

  pub(crate) fn write(self, bytes: &mut [u8], order: ByteOrder) {
    let encoded: Self = self.convert_byte_order(order);
    bytes[..RowVersionHeader_SIZE_BYTES].copy_from_slice(bytemuck::bytes_of(&encoded));
  }
}

fn invalid(place_id: db7_err::PlaceId, code: db7_err::ErrorCode, message: &'static str) -> io::Error {
  db7_err::new(place_id, code, io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
#[path = "aa_row_version_aatst.rs"]
mod tests;
