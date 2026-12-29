//! Проверки двоичного формата позиции выдачи транзакций.
//!
//! Сверяют расположение полей, CRC и откат к предыдущему поколению.

use db7_fs::{FileMode, FileSystem, MemoryFileSystem, StorageFile};

use super::*;

/// Проверяет асинхронную публикацию курсора и восстановление предыдущей копии после усечения.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn load_async__recovers_previous_generation_after_truncation() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let file: Box<dyn db7_fs::StorageFile> = db7_fs::FileSystem::open(&fs, &fs.directory().join("db.meta"), FileMode::CreateNew).await?;
  let first: TransactionCursor = TransactionCursor { epoch: 2, last: 1, overlapping: true, generation: 0 };
  let next: TransactionCursor = TransactionCursor { last: 2, generation: 1, ..first };

  //
  //
  first.store(file.as_ref()).await?;
  next.store(file.as_ref()).await?;
  let latest: Option<TransactionCursor> = TransactionCursor::load(file.as_ref()).await?;
  file.set_len(8192 + 24).await?;
  let recovered: Option<TransactionCursor> = TransactionCursor::load(file.as_ref()).await?;
  //
  //

  assert_eq!(latest, Some(next));
  assert_eq!(recovered, Some(first));
  Ok(())
}

/// Проверяет представление курсора с последним ID 1 и восстановление предыдущей копии при усечении.
#[tokio::test]
#[rustfmt::skip]
async fn preserves_cursor_wire_format_and_recovers_truncated_slot() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let file: Box<dyn StorageFile> = fs.open(&fs.directory()
                                              .join("db.meta"),
                                           FileMode::CreateNew).await?;
  let first: TransactionCursor = TransactionCursor { epoch: 2, last: 1, overlapping: true, generation: 0 };
  let next: TransactionCursor = TransactionCursor { last: 2, generation: 1, ..first };

  //
  //
  first.store(file.as_ref()).await?;
  next.store(file.as_ref()).await?;
  let first_bytes: Vec<u8> = file.read_exact_at(4096, vec![0; 25]).await?;
  let latest: Option<TransactionCursor> = TransactionCursor::load(file.as_ref()).await?;
  file.set_len(8192 + 24).await?;
  let recovered: Option<TransactionCursor> = TransactionCursor::load(file.as_ref()).await?;
  //
  //

  assert_eq!(&first_bytes[..21], b"DB7E\0\0\0\0\0\0\0\0\x02\0\0\0\x01\0\0\0\x01");
  assert_eq!(&first_bytes[21..], &crc32(&first_bytes[..21]).to_le_bytes());

  assert_eq!(latest, Some(next));
  assert_eq!(recovered, Some(first));
  Ok(())
}
