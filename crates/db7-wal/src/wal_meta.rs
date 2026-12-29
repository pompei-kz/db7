//! Двоичный формат метаданных предварительного журнала.
//!
//! Хранит два поколения в раздельных областях файла и выбирает последнюю копию с корректной контрольной суммой.

use db7_err::p;

use std::io;

use db7_common::{ByteOrder, crc32};
use db7_fs::StorageFile;

use crate::{WalMeta, WalOptions, WalRecordRef_DATA, aa_wal::invalid};

const SLOT_BYTES: usize = size_of::<WalMetaRecord_DATA>();
const _: () = assert!(SLOT_BYTES == 50);
const SLOT_STRIDE: u64 = 4096;
#[cfg(test)]
const DATA_BYTES: usize = size_of::<WalMetaPayload_DATA>();

/// Поля метаданных журнала, покрываемые контрольной суммой.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct WalMetaPayload_DATA {

  /// Сигнатура и версия формата.
  header: [u8; 5],

  /// Код порядка байтов.
  byte_order: u8,

  /// Размер сегмента.
  segment_size: u32,

  /// Число сегментов на файл.
  segments_per_file: u32,

  /// Позиция начала повтора.
  redo: WalRecordRef_DATA,

  /// Подтверждённая граница.
  durable_end: WalRecordRef_DATA,

  /// Номер поколения.
  generation: u64,
}

/// Двоичная копия метаданных журнала.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct WalMetaRecord_DATA {

  /// Содержимое копии.
  payload: WalMetaPayload_DATA,

  /// CRC содержимого.
  checksum: u32,
}

impl WalMetaPayload_DATA {
  fn convert(self, order: ByteOrder) -> Self {
    let Self { header, byte_order, segment_size, segments_per_file, redo, durable_end, generation }: Self = self;
    Self { header,
           byte_order,
           segment_size: order.convert_u32(segment_size),
           segments_per_file: order.convert_u32(segments_per_file),
           redo: redo.convert(order),
           durable_end: durable_end.convert(order),
           generation: order.convert_u64(generation) }
  }
}

pub(crate) fn store(file: &dyn StorageFile, meta: WalMeta) -> io::Result<()> {
  let order: ByteOrder = meta.options
                             .byte_order;
  let payload: WalMetaPayload_DATA = WalMetaPayload_DATA { header: *b"DB7W\x01",
                                                           byte_order: order as u8,
                                                           segment_size: meta.options
                                                                             .segment_size_bytes,
                                                           segments_per_file: meta.options
                                                                                  .segment_count_on_file,
                                                           redo: meta.redo,
                                                           durable_end: meta.durable_end,
                                                           generation: meta.generation }.convert(order);
  let record: WalMetaRecord_DATA = WalMetaRecord_DATA { payload, checksum: order.convert_u32(crc32(bytemuck::bytes_of(&payload))) };
  file.write_all_at(meta.generation % 2 * SLOT_STRIDE, bytemuck::bytes_of(&record))
      .map_err(|error: io::Error| {
        db7_err::with_parameters(db7_err::with_place(p!(ponF2pCnUn), error),
                                 [db7_err::ErrorParameter::Unsigned { name: "generation", value: meta.generation },
                                  db7_err::ErrorParameter::Unsigned { name: "offset", value: meta.generation % 2 * SLOT_STRIDE }])
      })?;
  file.sync_all()
      .map_err(|error: io::Error| {
        db7_err::with_parameter(db7_err::with_place(p!(SvO29u4y41), error),
                                db7_err::ErrorParameter::Unsigned { name: "generation", value: meta.generation })
      })
}

pub(crate) fn load(file: &dyn StorageFile) -> io::Result<WalMeta> {
  let first: Option<WalMeta> = read_slot(file, 0)?;
  let second: Option<WalMeta> = read_slot(file, 1)?;
  [first, second].into_iter()
                 .flatten()
                 .max_by_key(|meta: &WalMeta| meta.generation)
                 .ok_or_else(|| {
                   db7_err::with_parameter(invalid(p!(CuIZVYr6ET),
                                                   db7_err::ErrorCode::NoValidWalMetadataCopy,
                                                   "no valid WAL metadata copy"),
                                           db7_err::ErrorParameter::Unsigned { name: "copies_checked", value: 2 })
                 })
}

fn read_slot(file: &dyn StorageFile, slot: u64) -> io::Result<Option<WalMeta>> {
  let mut bytes: [u8; SLOT_BYTES] = [0; SLOT_BYTES];
  match file.read_exact_at(slot * SLOT_STRIDE, &mut bytes)
            .map_err(|error: io::Error| {
              db7_err::with_parameters(db7_err::with_place(p!(angfRbxxtH), error),
                                       [db7_err::ErrorParameter::Unsigned { name: "slot", value: slot },
                                        db7_err::ErrorParameter::Unsigned { name: "offset", value: slot * SLOT_STRIDE }])
            }) {
    Ok(()) => (),
    Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
    Err(error) => return Err(error),
  }
  let record: WalMetaRecord_DATA = bytemuck::pod_read_unaligned(&bytes);
  let raw: WalMetaPayload_DATA = record.payload;
  if raw.header != *b"DB7W\x01" {
    return Ok(None);
  }
  let Some(order): Option<ByteOrder> = ByteOrder::from_code(raw.byte_order) else {
    return Ok(None);
  };
  if order.convert_u32(record.checksum) != crc32(bytemuck::bytes_of(&raw)) {
    return Ok(None);
  }
  let payload: WalMetaPayload_DATA = raw.convert(order);
  let meta: WalMeta = WalMeta { options: WalOptions { byte_order: order,
                                                      segment_size_bytes: payload.segment_size,
                                                      segment_count_on_file: payload.segments_per_file },
                                redo: payload.redo,
                                durable_end: payload.durable_end,
                                generation: payload.generation };
  let size: u32 = meta.options
                      .segment_size_bytes;
  if meta.generation % 2 != slot
     || meta.redo > meta.durable_end
     || meta.redo
            .offset_in_segment
        >= size
     || meta.durable_end
            .offset_in_segment
        >= size
  {
    return Ok(None);
  }
  Ok(Some(meta))
}

#[cfg(test)]
#[path = "wal_meta_aatst.rs"]
mod tests;
