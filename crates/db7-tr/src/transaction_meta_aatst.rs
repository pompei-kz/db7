//! Проверки копий метаданных транзакций.
//!
//! Проверяют выбор последней валидной границы выдачи после неполной публикации.

use db7_fs::{FileMode, FileSystem, MemoryFileSystem, StorageFile};

use super::*;

/// Проверяет асинхронную запись и восстановление предыдущих метаданных транзакций после повреждения новой копии.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn load_async__recovers_previous_generation() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let path: std::path::PathBuf = fs.directory().join("tr.meta");
  let file: Box<dyn db7_fs::StorageFile> = db7_fs::FileSystem::open(&fs, &path, FileMode::CreateNew).await?;
  let first: TransactionMeta = TransactionMeta { options: TransactionOptions::default(), epoch: 0, last: None, generation: 0 };
  let second: TransactionMeta = TransactionMeta { last: TransactionShortId::new(2), generation: 1, ..first };

  //
  //
  store(file.as_ref(), first).await?;
  store(file.as_ref(), second).await?;
  let latest: TransactionMeta = load(file.as_ref()).await?;
  file.write_all_at(SLOT_STRIDE + 20, vec![1]).await?;
  let recovered: TransactionMeta = load(file.as_ref()).await?;
  //
  //

  assert_eq!(latest, second);
  assert_eq!(recovered, first);
  Ok(())
}

/// Проверяет восстановление старой копии при повреждении последнего поколения.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn load__falls_back_to_previous_generation() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let file: Box<dyn StorageFile> = fs.open(&fs.directory()
                                              .join("tr.meta"),
                                           FileMode::CreateNew).await?;
  let first: TransactionMeta = TransactionMeta { options: TransactionOptions::default(), epoch: 0, last: None, generation: 0 };
  let second: TransactionMeta = TransactionMeta { last: TransactionShortId::new(2), generation: 1, ..first };
  store(file.as_ref(), first).await?;
  store(file.as_ref(), second).await?;

  //
  //
  let latest: TransactionMeta = load(file.as_ref()).await?;
  file.write_all_at(SLOT_STRIDE + 20, vec![1]).await?;
  let recovered: TransactionMeta = load(file.as_ref()).await?;
  //
  //

  assert_eq!(latest, second);
  assert_eq!(recovered, first);
  Ok(())
}
