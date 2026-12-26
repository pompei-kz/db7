//! Двоичный формат метаданных предварительного журнала.
//!
//! Хранит два поколения в раздельных областях файла и выбирает последнюю копию с корректной контрольной суммой.

use std::io;

use db7_common::ByteOrder;
use db7_fs::StorageFile;

use crate::{WalMeta, WalOptions, WalRecordRef, aa_wal::invalid};

const SLOT_BYTES: usize = 50;
const SLOT_STRIDE: u64 = 4096;
const DATA_BYTES: usize = SLOT_BYTES - 4;

pub(crate) fn store(file: &dyn StorageFile, meta: WalMeta) -> io::Result<()> {
  let mut bytes: [u8; SLOT_BYTES] = [0; SLOT_BYTES];
  bytes[..5].copy_from_slice(b"DB7W\x01");
  bytes[5] = meta.options.byte_order as u8;
  let order: ByteOrder = meta.options.byte_order;
  order.put(&mut bytes[6..10], meta.options.segment_size_bytes.into());
  order.put(&mut bytes[10..14], meta.options.segment_count_on_file.into());
  put_ref(&mut bytes[14..26], order, meta.redo);
  put_ref(&mut bytes[26..38], order, meta.durable_end);
  order.put(&mut bytes[38..46], meta.generation);
  let checksum: u32 = crc32(&bytes[..DATA_BYTES]);
  order.put(&mut bytes[DATA_BYTES..], checksum.into());
  file.write_all_at(meta.generation % 2 * SLOT_STRIDE, &bytes)?;
  file.sync_all()
}

pub(crate) fn load(file: &dyn StorageFile) -> io::Result<WalMeta> {
  let first: Option<WalMeta> = read_slot(file, 0)?;
  let second: Option<WalMeta> = read_slot(file, 1)?;
  [first, second]
    .into_iter()
    .flatten()
    .max_by_key(|meta: &WalMeta| meta.generation)
    .ok_or_else(|| invalid("no valid WAL metadata copy"))
}

fn read_slot(file: &dyn StorageFile, slot: u64) -> io::Result<Option<WalMeta>> {
  let mut bytes: [u8; SLOT_BYTES] = [0; SLOT_BYTES];
  match file.read_exact_at(slot * SLOT_STRIDE, &mut bytes) {
    Ok(()) => (),
    Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
    Err(error) => return Err(error),
  }
  if &bytes[..5] != b"DB7W\x01" {
    return Ok(None);
  }
  let Some(order): Option<ByteOrder> = ByteOrder::from_code(bytes[5]) else {
    return Ok(None);
  };
  if order.read(&bytes[DATA_BYTES..]) != u64::from(crc32(&bytes[..DATA_BYTES])) {
    return Ok(None);
  }
  let meta: WalMeta = WalMeta {
    options: WalOptions {
      byte_order: order,
      segment_size_bytes: order.read(&bytes[6..10]) as u32,
      segment_count_on_file: order.read(&bytes[10..14]) as u32,
    },
    redo: read_ref(&bytes[14..26], order),
    durable_end: read_ref(&bytes[26..38], order),
    generation: order.read(&bytes[38..46]),
  };
  let size: u32 = meta.options.segment_size_bytes;
  if meta.generation % 2 != slot
    || meta.redo > meta.durable_end
    || meta.redo.offset_in_segment >= size
    || meta.durable_end.offset_in_segment >= size
  {
    return Ok(None);
  }
  Ok(Some(meta))
}

fn put_ref(bytes: &mut [u8], order: ByteOrder, position: WalRecordRef) {
  order.put(&mut bytes[..8], position.segment_index);
  order.put(&mut bytes[8..], position.offset_in_segment.into());
}

fn read_ref(bytes: &[u8], order: ByteOrder) -> WalRecordRef {
  WalRecordRef {
    segment_index: order.read(&bytes[..8]),
    offset_in_segment: order.read(&bytes[8..]) as u32,
  }
}

fn crc32(bytes: &[u8]) -> u32 {
  let mut crc: u32 = u32::MAX;
  for &byte in bytes {
    crc ^= u32::from(byte);
    for _ in 0..8 {
      crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
    }
  }
  !crc
}

#[cfg(test)]
#[path = "wal_meta_aatst.rs"]
mod tests;
