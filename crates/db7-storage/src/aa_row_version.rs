//! Общие типы версий строк физической таблицы.
//!
//! Задаёт постоянный адрес кортежа и бинарный формат его транзакционного заголовка.

use std::io;

use db7_tr::TransactionShortId;

use crate::SegmentIndex;

pub(crate) const HEADER_BYTES: usize = 9;
const FROZEN: u8 = 1;

/// Адрес версии строки в наборе DATA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub struct RowVersionRef {

  /// Идентификатор линии физической таблицы.
  pub table_id: u32,

  /// Индекс сегмента в наборе DATA.
  pub segment: SegmentIndex,

  /// Индекс кортежа в сегменте.
  pub tuple_index: usize,
}

/// Поля транзакционного заголовка кортежа.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub struct RowVersionHeader {

  /// ID создателя или служебное значение окончательного исхода.
  pub created_by_transaction_id: u32,

  /// ID удаления, ноль для отсутствия и единица для окончательного удаления.
  pub invalidated_by_transaction_id: u32,

  /// Создание зафиксировано и предшествует всем снимкам.
  pub created_by_transaction_id_frozen: bool,
}

impl RowVersionHeader {
  /// Создаёт заголовок новой версии.
  pub fn new(creator: TransactionShortId) -> Self {
    Self {
      created_by_transaction_id: creator.get(),
      invalidated_by_transaction_id: 0,
      created_by_transaction_id_frozen: false,
    }
  }

  pub(crate) fn decode(bytes: &[u8]) -> io::Result<Self> {
    if bytes.len() < HEADER_BYTES || bytes[8] & !FROZEN != 0 {
      return Err(invalid("invalid row version header"));
    }

    let creator: u32 = u32::from_le_bytes(bytes[..4].try_into().unwrap());
    let frozen: bool = bytes[8] & FROZEN != 0;

    if creator == 0 || (frozen && creator != 2) {
      return Err(invalid("invalid row creator"));
    }

    Ok(Self {
      created_by_transaction_id: creator,
      invalidated_by_transaction_id: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
      created_by_transaction_id_frozen: frozen,
    })
  }

  pub(crate) fn write(self, bytes: &mut [u8]) {
    bytes[..4].copy_from_slice(&self.created_by_transaction_id.to_le_bytes());
    bytes[4..8].copy_from_slice(&self.invalidated_by_transaction_id.to_le_bytes());
    bytes[8] = u8::from(self.created_by_transaction_id_frozen);
  }
}

fn invalid(message: &'static str) -> io::Error {
  io::Error::new(io::ErrorKind::InvalidData, message)
}
