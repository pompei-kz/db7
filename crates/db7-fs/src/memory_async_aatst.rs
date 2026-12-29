//! Проверки асинхронного файлового интерфейса для реализации в памяти.
//!
//! Проверяют позиционные операции, режимы открытия и блокировки дескрипторов.

use std::{io, path::PathBuf};

use crate::{FileMode, FileSystem, MemoryFileSystem, StorageFile};

/// Проверяет запись, чтение по смещению и ошибки при неполном чтении.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn read_exact_at__reads_at_offset_and_reports_eof() -> io::Result<()> {

  let memory: MemoryFileSystem = MemoryFileSystem::default();
  let fs: &dyn FileSystem = &memory;
  let path: PathBuf = memory.directory().join("data");
  let file: Box<dyn StorageFile> = fs.open(&path, FileMode::CreateNew).await?;
  file.write_all_at(2, b"abc".to_vec()).await?;
  file.sync_all().await?;

  //
  //
  let bytes: Vec<u8> = file.read_exact_at(1, vec![0; 3]).await?;
  let error: io::Error = file.read_exact_at(4, vec![0; 2]).await.unwrap_err();
  //
  //

  assert_eq!(bytes, b"\0ab");
  assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
  assert_eq!(file.size_bytes().await?, 5);
  Ok(())
}

/// Проверяет атомарное создание и общую блокировку независимых дескрипторов.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn open__preserves_creation_and_lock_semantics() -> io::Result<()> {

  let memory: MemoryFileSystem = MemoryFileSystem::default();
  let fs: &dyn FileSystem = &memory;
  let path: PathBuf = memory.directory().join("data");
  let file: Box<dyn StorageFile> = fs.open(&path, FileMode::CreateNew).await?;
  file.try_lock().await?;

  //
  //
  let duplicate: Option<io::Error> = fs.open(&path, FileMode::CreateNew).await.err();
  let second: Box<dyn StorageFile> = fs.open(&path, FileMode::ReadWrite).await?;
  let lock_error: io::Error = second.try_lock().await.unwrap_err();
  //
  //

  assert_eq!(duplicate.unwrap().kind(), io::ErrorKind::AlreadyExists);
  assert_eq!(lock_error.kind(), io::ErrorKind::WouldBlock);
  drop(file);
  second.try_lock().await?;
  Ok(())
}
