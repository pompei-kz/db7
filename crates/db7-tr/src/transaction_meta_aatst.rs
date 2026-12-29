//! Проверки копий метаданных транзакций.
//!
//! Проверяют выбор последней валидной границы выдачи после неполной публикации.

use db7_fs::{FileMode, FileSystem, MemoryFileSystem};

use super::*;

/// Проверяет восстановление старой копии при повреждении последнего поколения.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn load__falls_back_to_previous_generation() -> io::Result<()> {
  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let file: Box<dyn StorageFile> = fs.open(&fs.directory()
                                              .join("tr.meta"),
                                           FileMode::CreateNew)?;
  let first: TransactionMeta = TransactionMeta { options: TransactionOptions::default(), epoch: 0, last: None, generation: 0 };
  let second: TransactionMeta = TransactionMeta { last: TransactionShortId::new(2), generation: 1, ..first };
  store(file.as_ref(), first)?;
  store(file.as_ref(), second)?;

  //
  //
  let latest: TransactionMeta = load(file.as_ref())?;
  file.write_all_at(SLOT_STRIDE + 20, &[1])?;
  let recovered: TransactionMeta = load(file.as_ref())?;
  //
  //

  assert_eq!(latest, second);
  assert_eq!(recovered, first);
  Ok(())
}
