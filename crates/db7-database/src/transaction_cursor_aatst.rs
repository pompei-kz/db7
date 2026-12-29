//! Проверки двоичного формата позиции выдачи транзакций.
//!
//! Сверяют расположение полей, CRC и откат к предыдущему поколению.

use db7_fs::{FileMode, FileSystem, MemoryFileSystem};

use super::*;

/// Проверяет представление курсора с последним ID 1 и восстановление предыдущей копии при усечении.
#[test]
fn preserves_cursor_wire_format_and_recovers_truncated_slot() -> io::Result<()> {
  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let file: Box<dyn StorageFile> = fs.open(&fs.directory()
                                              .join("db.meta"),
                                           FileMode::CreateNew)?;
  let first: TransactionCursor = TransactionCursor { epoch: 2, last: 1, overlapping: true, generation: 0 };
  let next: TransactionCursor = TransactionCursor { last: 2, generation: 1, ..first };
  let mut first_bytes: [u8; 25] = [0; 25];

  //
  //
  first.store(file.as_ref())?;
  next.store(file.as_ref())?;
  file.read_exact_at(4096, &mut first_bytes)?;
  let latest: Option<TransactionCursor> = TransactionCursor::load(file.as_ref())?;
  file.set_len(8192 + 24)?;
  let recovered: Option<TransactionCursor> = TransactionCursor::load(file.as_ref())?;
  //
  //

  assert_eq!(&first_bytes[..21], b"DB7E\0\0\0\0\0\0\0\0\x02\0\0\0\x01\0\0\0\x01");
  assert_eq!(&first_bytes[21..], &crc32(&first_bytes[..21]).to_le_bytes());

  assert_eq!(latest, Some(next));
  assert_eq!(recovered, Some(first));
  Ok(())
}
