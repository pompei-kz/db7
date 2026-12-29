//! Проверки резервного асинхронного доступа к реальной файловой системе.
//!
//! Проверяют позиционные операции и режимы открытия через общий асинхронный интерфейс.

use std::{io, path::PathBuf};

use crate::{FileMode, FileSystem, OsFallbackFileSystem, StorageFile};

use super::AsyncOsFallbackFile;

/// Проверяет запись и чтение по смещению, синхронизацию и повторное открытие файла.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn open__reads_and_writes_a_real_file_asynchronously() -> io::Result<()> {

  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let path: PathBuf = directory.path().join("data");
  let implementation: OsFallbackFileSystem = OsFallbackFileSystem;
  let fs: &dyn FileSystem = &implementation;
  let file: Box<dyn StorageFile> = fs.open(&path, FileMode::CreateNew).await?;

  //
  //
  file.write_all_at(2, b"abc".to_vec()).await?;
  file.sync_all().await?;
  let bytes: Vec<u8> = file.read_exact_at(1, vec![0; 3]).await?;
  let reopened: Box<dyn StorageFile> = fs.open(&path, FileMode::Read).await?;
  let persisted: Vec<u8> = reopened.read_exact_at(2, vec![0; 3]).await?;
  //
  //

  assert_eq!(bytes, b"\0ab");
  assert_eq!(persisted, b"abc");
  assert_eq!(file.size_bytes().await?, 5);
  Ok(())
}

/// Проверяет, что отменённая выполняющаяся операция не пропускает следующую операцию дескриптора.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn schedule__keeps_lock_until_cancelled_blocking_operation_finishes() -> io::Result<()> {

  let memory: crate::MemoryFileSystem = crate::MemoryFileSystem::default();
  let path: PathBuf = memory.directory().join("data");
  let file: Box<dyn crate::blocking_storage::SyncStorageFile> = crate::blocking_storage::SyncFileSystem::open(&memory, &path, FileMode::CreateNew)?;
  let file: std::sync::Arc<AsyncOsFallbackFile> = std::sync::Arc::new(AsyncOsFallbackFile {
    file: std::sync::Arc::from(file),
    gate: std::sync::Arc::new(async_lock::Mutex::new(())),
  });
  let (entered, observed): (async_channel::Sender<()>, async_channel::Receiver<()>) = async_channel::bounded(1);
  let (release, wait): (async_channel::Sender<()>, async_channel::Receiver<()>) = async_channel::bounded(1);
  let first_file: std::sync::Arc<AsyncOsFallbackFile> = file.clone();
  let first: tokio::task::JoinHandle<io::Result<()>> = tokio::spawn(async move {
    first_file.schedule(move |_: std::sync::Arc<dyn crate::blocking_storage::SyncStorageFile>| {
      entered.send_blocking(()).unwrap();
      wait.recv_blocking().unwrap();
      Ok(())
    }).await
  });
  observed.recv().await.unwrap();

  //
  //
  first.abort();
  let mut second: crate::FileFuture<'_, ()> = file.schedule(|_: std::sync::Arc<dyn crate::blocking_storage::SyncStorageFile>| Ok(()));
  let poll: std::task::Poll<io::Result<()>> = std::future::poll_fn(|context: &mut std::task::Context<'_>| std::task::Poll::Ready(second.as_mut().poll(context))).await;
  release.send(()).await.unwrap();
  //
  //

  assert!(poll.is_pending());
  second.await?;
  Ok(())
}
