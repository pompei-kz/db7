//! Долговечная позиция выдачи ID в метаданных БД.
//!
//! Две копии после неизменяемого заголовка db.meta защищают перенос эпохи и границы выдачи.

use std::io;

use db7_common::{ByteOrder, crc32};
use db7_fs::StorageFile;

const ORDER: ByteOrder = ByteOrder::LittleEndian;
const STRIDE: u64 = 4096;
const SLOT_BYTES: usize = 25;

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
  pub fn load(file: &dyn StorageFile) -> io::Result<Option<Self>> {
    let mut latest: Option<Self> = None;
    for index in 0..2u64 {
      let mut bytes: [u8; SLOT_BYTES] = [0; SLOT_BYTES];
      match file.read_exact_at((index + 1) * STRIDE, &mut bytes) {
        Ok(()) => (),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => continue,
        Err(error) => return Err(error),
      }
      if &bytes[..4] != b"DB7E" || ORDER.read(&bytes[21..]) != u64::from(crc32(&bytes[..21])) {
        continue;
      }
      let cursor: Self = Self {
        generation: ORDER.read(&bytes[4..12]),
        epoch: ORDER.read(&bytes[12..16]) as u32,
        last: ORDER.read(&bytes[16..20]) as u32,
        overlapping: bytes[20] == 1,
      };
      if cursor.generation % 2 != index
        || bytes[20] > 1
        || cursor.last == 1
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
  pub fn store(self, file: &dyn StorageFile) -> io::Result<()> {
    let mut bytes: [u8; SLOT_BYTES] = [0; SLOT_BYTES];
    bytes[..4].copy_from_slice(b"DB7E");
    ORDER.put(&mut bytes[4..12], self.generation);
    ORDER.put(&mut bytes[12..16], self.epoch.into());
    ORDER.put(&mut bytes[16..20], self.last.into());
    bytes[20] = u8::from(self.overlapping);
    let checksum: u32 = crc32(&bytes[..21]);
    ORDER.put(&mut bytes[21..], checksum.into());
    file.write_all_at((1 + self.generation % 2) * STRIDE, &bytes)?;
    file.sync_all()
  }
}
