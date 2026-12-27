//! Чтение и публикация границы выдачи идентификаторов.
//!
//! Использует две копии метаданных с поколениями и контрольными суммами.

use std::io;

use db7_common::{ByteOrder, crc32};
use db7_fs::StorageFile;

use crate::{TransactionOptions, TransactionShortId};

const SLOT_STRIDE: u64 = 4096;
const SLOT_BYTES: usize = 33;
const HEADER: &[u8; 5] = b"DB7T\x01";
const ORDER: ByteOrder = ByteOrder::LittleEndian;

/// Подтверждённая граница выдачи и постоянные параметры транзакций.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub(crate) struct TransactionMeta {

  /// Размеры сегментов и файлов.
  pub(crate) options: TransactionOptions,

  /// Эпоха выдачи.
  pub(crate) epoch: u32,

  /// Последний выданный идентификатор в эпохе.
  pub(crate) last: Option<TransactionShortId>,

  /// Поколение копии метаданных.
  pub(crate) generation: u64,
}

pub(crate) fn store(file: &dyn StorageFile, meta: TransactionMeta) -> io::Result<()> {
  let mut bytes: [u8; SLOT_BYTES] = [0; SLOT_BYTES];
  bytes[..5].copy_from_slice(HEADER);
  ORDER.put(&mut bytes[5..9], meta.options.segment_size_bytes.into());
  ORDER.put(&mut bytes[9..13], meta.options.segment_count_in_file.into());
  ORDER.put(&mut bytes[13..17], meta.epoch.into());
  ORDER.put(&mut bytes[17..21], meta.last.map_or(0, TransactionShortId::get).into());
  ORDER.put(&mut bytes[21..29], meta.generation);
  let checksum: u32 = crc32(&bytes[..29]);
  ORDER.put(&mut bytes[29..], checksum.into());

  file.write_all_at(meta.generation % 2 * SLOT_STRIDE, &bytes)?;
  file.sync_all()
}

pub(crate) fn load(file: &dyn StorageFile) -> io::Result<TransactionMeta> {
  let first: Option<TransactionMeta> = read_slot(file, 0)?;
  let second: Option<TransactionMeta> = read_slot(file, 1)?;
  [first, second]
    .into_iter()
    .flatten()
    .max_by_key(|meta: &TransactionMeta| meta.generation)
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no valid transaction metadata copy"))
}

fn read_slot(file: &dyn StorageFile, slot: u64) -> io::Result<Option<TransactionMeta>> {
  let mut bytes: [u8; SLOT_BYTES] = [0; SLOT_BYTES];
  match file.read_exact_at(slot * SLOT_STRIDE, &mut bytes) {
    Ok(()) => (),
    Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
    Err(error) => return Err(error),
  }
  let generation: u64 = ORDER.read(&bytes[21..29]);
  let last: u32 = ORDER.read(&bytes[17..21]) as u32;
  if &bytes[..5] != HEADER || generation % 2 != slot || last == 1 || ORDER.read(&bytes[29..]) != u64::from(crc32(&bytes[..29])) {
    return Ok(None);
  }
  let options: TransactionOptions = TransactionOptions {
    segment_size_bytes: ORDER.read(&bytes[5..9]) as u32,
    segment_count_in_file: ORDER.read(&bytes[9..13]) as u32,
  };
  if options.validate(usize::MAX).is_err() {
    return Ok(None);
  }
  Ok(Some(TransactionMeta {
    options,
    epoch: ORDER.read(&bytes[13..17]) as u32,
    last: TransactionShortId::new(last),
    generation,
  }))
}

#[cfg(test)]
#[path = "transaction_meta_aatst.rs"]
mod tests;
