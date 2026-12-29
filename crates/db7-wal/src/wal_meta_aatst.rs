//! Проверки двоичного формата метаданных WAL.
//!
//! Сверяют байтовые представления и выбор предыдущей копии после повреждения последней.

use db7_fs::{FileMode, FileSystem, MemoryFileSystem};

use super::*;

/// Проверяет порядок байтов обоих форматов и выбор предыдущего поколения после повреждения новой копии.
#[test]
fn stores_both_byte_orders_and_recovers_old_metadata() -> io::Result<()> {
  for order in [ByteOrder::LittleEndian, ByteOrder::BigEndian] {
    let fs: MemoryFileSystem = MemoryFileSystem::default();
    let path: std::path::PathBuf = fs.directory()
                                     .join("WL.meta");
    let file: Box<dyn StorageFile> = fs.open(&path, FileMode::CreateNew)?;
    let first: WalMeta = WalMeta { options: WalOptions { byte_order: order, ..WalOptions::default() },
                                   redo: WalRecordRef_DATA::default(),
                                   durable_end: WalRecordRef_DATA { segment_index: 0, offset_in_segment: 12 },
                                   generation: 0 };
    let second: WalMeta = WalMeta { redo: first.durable_end, generation: 1, ..first };

    //
    //
    store(file.as_ref(), first)?;
    store(file.as_ref(), second)?;
    let latest: WalMeta = load(file.as_ref())?;
    file.write_all_at(SLOT_STRIDE + 15, &[42])?;
    let recovered: WalMeta = load(file.as_ref())?;
    //
    //

    assert_eq!(latest, second);
    assert_eq!(recovered, first);

    let bytes: Vec<u8> = fs.read(&path)?;
    let size: [u8; 4] = match order {
      ByteOrder::LittleEndian => 8192u32.to_le_bytes(),
      ByteOrder::BigEndian => 8192u32.to_be_bytes(),
    };
    assert_eq!(&bytes[6..10], &size);
  }
  Ok(())
}

/// Проверяет отказ при неизвестной версии, коде порядка байтов и смещении за пределами сегмента.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn load__rejects_invalid_version_byte_order_and_position() -> io::Result<()> {
  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let path: std::path::PathBuf = fs.directory()
                                   .join("WL.meta");
  let file: Box<dyn StorageFile> = fs.open(&path, FileMode::CreateNew)?;
  let meta: WalMeta = WalMeta { options: WalOptions { byte_order: ByteOrder::LittleEndian, ..WalOptions::default() },
                                redo: WalRecordRef_DATA::default(),
                                durable_end: WalRecordRef_DATA::default(),
                                generation: 0 };
  store(file.as_ref(), meta)?;
  let baseline: Vec<u8> = fs.read(&path)?;

  //
  //
  let mut errors: Vec<io::ErrorKind> = Vec::new();
  for (offset, value) in [(4, 2), (5, 2), (35, 32)] {
    let mut bytes: Vec<u8> = baseline.clone();
    bytes[offset] = value;
    let checksum: u32 = crc32(&bytes[..DATA_BYTES]);
    bytes[DATA_BYTES..].copy_from_slice(&checksum.to_le_bytes());
    file.write_all_at(0, &bytes)?;
    errors.push(load(file.as_ref()).unwrap_err()
                                   .kind());
  }
  //
  //

  assert_eq!(errors, [io::ErrorKind::InvalidData; 3]);
  Ok(())
}
