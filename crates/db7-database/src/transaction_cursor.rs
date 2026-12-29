//! Долговечная позиция выдачи ID в метаданных БД.
//!
//! Две копии после неизменяемого заголовка db.meta защищают перенос эпохи и границы выдачи.

use db7_err::p;

use std::io;

use db7_common::{ByteOrder, crc32};

const ORDER: ByteOrder = ByteOrder::LittleEndian;
const STRIDE: u64 = 4096;
const SLOT_BYTES: usize = size_of::<CursorRecord_DATA>();
const _: () = assert!(SLOT_BYTES == 25);

/// Поля копии курсора, покрываемые контрольной суммой.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct CursorPayload_DATA {

  /// Сигнатура копии.
  magic: [u8; 4],

  /// Номер поколения.
  generation: u64,

  /// Эпоха выдачи.
  epoch: u32,

  /// Последний выданный ID.
  last: u32,

  /// Код переходного режима.
  overlapping: u8,
}

/// Полная запись курсора.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct CursorRecord_DATA {

  /// Данные курсора.
  payload: CursorPayload_DATA,

  /// CRC данных в файловом порядке.
  checksum: u32,
}

impl CursorPayload_DATA {
  fn convert(self) -> Self {
    let Self { magic, generation, epoch, last, overlapping }: Self = self;
    Self { magic, generation: ORDER.convert_u64(generation), epoch: ORDER.convert_u32(epoch), last: ORDER.convert_u32(last), overlapping }
  }
}

/// Состояние выдачи коротких идентификаторов транзакций.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub struct TransactionCursor {

  /// Текущая эпоха.
  pub epoch: u32,

  /// Последний выданный ID текущей эпохи. Ноль обозначает пустую эпоху.
  pub last: u32,

  /// Допускает оставшиеся ID из верхней зоны предыдущей эпохи.
  pub overlapping: bool,

  /// Поколение опубликованной копии.
  pub generation: u64,
}

impl TransactionCursor {
  /// Читает последнюю целую копию. Отсутствие обеих копий допускается до переноса старого формата.
  #[rustfmt::skip]
  pub async fn load(file: &dyn db7_fs::StorageFile) -> io::Result<Option<Self>> {

    let mut latest: Option<Self> = None;
    for index in 0..2u64 {
      let bytes: Vec<u8> = match file.read_exact_at((index + 1) * STRIDE, vec![0; SLOT_BYTES]).await
                .map_err(|error: io::Error| {
                  db7_err::with_parameters(db7_err::with_place(p!(HHY78fl8xm), error),
                                           [db7_err::ErrorParameter::Unsigned { name: "slot", value: index },
                                            db7_err::ErrorParameter::Unsigned { name: "offset", value: (index + 1) * STRIDE }])
                }) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => continue,
        Err(error) => return Err(error),
      };
      let record: CursorRecord_DATA = bytemuck::pod_read_unaligned(&bytes);
      let raw: CursorPayload_DATA = record.payload;
      if raw.magic != *b"DB7E" || ORDER.convert_u32(record.checksum) != crc32(bytemuck::bytes_of(&raw)) {
        continue;
      }
      let data: CursorPayload_DATA = raw.convert();
      let cursor: Self = Self { generation: data.generation, epoch: data.epoch, last: data.last, overlapping: data.overlapping == 1 };
      if cursor.generation % 2 != index
         || data.overlapping > 1
         || (cursor.overlapping && (cursor.epoch == 0 || u64::from(cursor.last) * 10 >= 3 * (1u64 << 32)))
      {
        continue;
      }
      if latest.is_none_or(|previous: Self| cursor.generation > previous.generation) {
        latest = Some(cursor);
      }
    }
    Ok(latest)
  }

  /// Публикует и синхронизирует выбранное поколение курсора.
  #[rustfmt::skip]
  pub async fn store(self, file: &dyn db7_fs::StorageFile) -> io::Result<()> {

    let payload: CursorPayload_DATA = CursorPayload_DATA { magic: *b"DB7E",
                                                           generation: self.generation,
                                                           epoch: self.epoch,
                                                           last: self.last,
                                                           overlapping: u8::from(self.overlapping) }.convert();
    let record: CursorRecord_DATA = CursorRecord_DATA { payload, checksum: ORDER.convert_u32(crc32(bytemuck::bytes_of(&payload))) };
    file.write_all_at((1 + self.generation % 2) * STRIDE, bytemuck::bytes_of(&record).to_vec()).await
        .map_err(|error: io::Error| {
          db7_err::with_parameters(db7_err::with_place(p!(Cw93absHm5), error),
                                   [db7_err::ErrorParameter::Unsigned { name: "generation", value: self.generation },
                                    db7_err::ErrorParameter::Unsigned { name: "offset", value: (1 + self.generation % 2) * STRIDE }])
        })?;
    file.sync_all().await
        .map_err(|error: io::Error| {
          db7_err::with_parameter(db7_err::with_place(p!(KUBH10YnGF), error),
                                  db7_err::ErrorParameter::Unsigned { name: "generation", value: self.generation })
        })
  }
}

#[cfg(test)]
#[path = "transaction_cursor_aatst.rs"]
mod tests;
