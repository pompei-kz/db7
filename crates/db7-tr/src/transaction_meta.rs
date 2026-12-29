//! Чтение и публикация границы выдачи идентификаторов.
//!
//! Использует две копии метаданных с поколениями и контрольными суммами.

use db7_err::p;

use std::io;

use db7_common::{ByteOrder, crc32};

use crate::{TransactionOptions, TransactionShortId};

const SLOT_STRIDE: u64 = 4096;
const SLOT_BYTES: usize = size_of::<MetaRecord_DATA>();
const _: () = assert!(SLOT_BYTES == 33);

/// Поля метаданных транзакций, покрываемые контрольной суммой.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct MetaPayload_DATA {

  /// Сигнатура и версия.
  header: [u8; 5],

  /// Размер сегмента.
  segment_size_bytes: u32,

  /// Число сегментов на файл.
  segment_count_in_file: u32,

  /// Сохранённая эпоха.
  epoch: u32,

  /// Последний короткий ID или ноль.
  last: u32,

  /// Номер поколения.
  generation: u64,
}

/// Полная двоичная копия метаданных.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct MetaRecord_DATA {

  /// Содержимое копии.
  payload: MetaPayload_DATA,

  /// CRC полей копии.
  checksum: u32,
}

impl MetaPayload_DATA {
  fn convert(self) -> Self {
    let Self { header, segment_size_bytes, segment_count_in_file, epoch, last, generation }: Self = self;
    Self { header,
           segment_size_bytes: ORDER.convert_u32(segment_size_bytes),
           segment_count_in_file: ORDER.convert_u32(segment_count_in_file),
           epoch: ORDER.convert_u32(epoch),
           last: ORDER.convert_u32(last),
           generation: ORDER.convert_u64(generation) }
  }
}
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

#[rustfmt::skip]
pub(crate) async fn store(file: &dyn db7_fs::StorageFile, meta: TransactionMeta) -> io::Result<()> {

  let payload: MetaPayload_DATA = MetaPayload_DATA { header: *HEADER,
                                                     segment_size_bytes: meta.options
                                                                             .segment_size_bytes,
                                                     segment_count_in_file: meta.options
                                                                                .segment_count_in_file,
                                                     epoch: meta.epoch,
                                                     last: meta.last
                                                               .map_or(0, TransactionShortId::get),
                                                     generation: meta.generation }.convert();
  let record: MetaRecord_DATA = MetaRecord_DATA { payload, checksum: ORDER.convert_u32(crc32(bytemuck::bytes_of(&payload))) };
  file.write_all_at(meta.generation % 2 * SLOT_STRIDE, bytemuck::bytes_of(&record).to_vec()).await
      .map_err(|error: io::Error| {
        db7_err::with_parameters(db7_err::with_place(p!(HLleotru6w), error),
                                 [db7_err::ErrorParameter::Unsigned { name: "generation", value: meta.generation },
                                  db7_err::ErrorParameter::Unsigned { name: "offset", value: meta.generation % 2 * SLOT_STRIDE },
                                  db7_err::ErrorParameter::Unsigned { name: "epoch",
                                                                      value: meta.epoch
                                                                                 .into() }])
      })?;
  file.sync_all().await
      .map_err(|error: io::Error| {
        db7_err::with_parameters(db7_err::with_place(p!(hIRWCK8yiN), error),
                                 [db7_err::ErrorParameter::Unsigned { name: "generation", value: meta.generation },
                                  db7_err::ErrorParameter::Unsigned { name: "epoch",
                                                                      value: meta.epoch
                                                                                 .into() }])
      })
}

#[rustfmt::skip]
pub(crate) async fn load(file: &dyn db7_fs::StorageFile) -> io::Result<TransactionMeta> {

  let first: Option<TransactionMeta> = read_slot(file, 0).await?;
  let second: Option<TransactionMeta> = read_slot(file, 1).await?;
  [first, second].into_iter()
                 .flatten()
                 .max_by_key(|meta: &TransactionMeta| meta.generation)
                 .ok_or_else(|| {
                   db7_err::with_parameter(db7_err::new(p!(P8Hr0vy930),
                                                        db7_err::ErrorCode::NoValidTransactionMetadataCopy,
                                                        io::ErrorKind::InvalidData,
                                                        "no valid transaction metadata copy"),
                                           db7_err::ErrorParameter::Unsigned { name: "copies_checked", value: 2 })
                 })
}

#[rustfmt::skip]
async fn read_slot(file: &dyn db7_fs::StorageFile, slot: u64) -> io::Result<Option<TransactionMeta>> {

  let bytes: Vec<u8> = match file.read_exact_at(slot * SLOT_STRIDE, vec![0; SLOT_BYTES]).await
            .map_err(|error: io::Error| {
              db7_err::with_parameters(db7_err::with_place(p!(UiDuPL5tht), error),
                                       [db7_err::ErrorParameter::Unsigned { name: "slot", value: slot },
                                        db7_err::ErrorParameter::Unsigned { name: "offset", value: slot * SLOT_STRIDE }])
            }) {
    Ok(bytes) => bytes,
    Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
    Err(error) => return Err(error),
  };
  let record: MetaRecord_DATA = bytemuck::pod_read_unaligned(&bytes);
  let raw: MetaPayload_DATA = record.payload;
  let data: MetaPayload_DATA = raw.convert();
  if &data.header != HEADER || data.generation % 2 != slot || ORDER.convert_u32(record.checksum) != crc32(bytemuck::bytes_of(&raw)) {
    return Ok(None);
  }
  let options: TransactionOptions =
    TransactionOptions { segment_size_bytes: data.segment_size_bytes, segment_count_in_file: data.segment_count_in_file };
  if options.validate(usize::MAX)
            .is_err()
  {
    return Ok(None);
  }
  Ok(Some(TransactionMeta { options, epoch: data.epoch, last: TransactionShortId::new(data.last), generation: data.generation }))
}

#[cfg(test)]
#[path = "transaction_meta_aatst.rs"]
mod tests;
