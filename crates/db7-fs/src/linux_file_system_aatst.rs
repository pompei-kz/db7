//! Проверки файлового драйвера Linux io_uring.
//!
//! Проверяет позиционный ввод-вывод и ошибку чтения за концом файла.

use std::{io, path::PathBuf};

use super::LinuxAsyncFile;
use crate::{FileMode, FileSystem, LinuxFileSystem, StorageFile};

/// Проверяет чтение и запись через io_uring, когда драйвер разрешён в среде запуска.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn open__reads_and_writes_at_offsets_using_io_uring() -> io::Result<()> {

  let driver: LinuxFileSystem = match LinuxFileSystem::new() {
    Ok(driver) => driver,
    Err(error) if std::env::var_os("DB7_REQUIRE_IO_URING").is_none() => {
      eprintln!("io_uring unavailable; native driver test skipped: {error}");
      return Ok(());
    }
    Err(error) => return Err(error),
  };
  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let path: PathBuf = directory.path().join("data");
  let file: Box<dyn StorageFile> = driver.open(&path, FileMode::CreateNew).await?;

  //
  //
  file.write_all_at(2, b"abc".to_vec()).await?;
  file.sync_all().await?;
  let bytes: Vec<u8> = file.read_exact_at(1, vec![0; 3]).await?;
  let error: io::Error = file.read_exact_at(4, vec![0; 2]).await.unwrap_err();
  //
  //

  assert_eq!(bytes, b"\0ab");
  assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
  assert_eq!(file.size_bytes().await?, 5);
  Ok(())
}

/// Проверяет, что отмена ожидания записи не освобождает буфер до завершения операции ядром.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn write_all_at__keeps_submitted_buffer_alive_when_future_is_dropped() -> io::Result<()> {

  let driver: LinuxFileSystem = match LinuxFileSystem::new() {
    Ok(driver) => driver,
    Err(error) if std::env::var_os("DB7_REQUIRE_IO_URING").is_none() => {
      eprintln!("io_uring unavailable; native driver test skipped: {error}");
      return Ok(());
    }
    Err(error) => return Err(error),
  };
  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let path: PathBuf = directory.path().join("data");
  let file: Box<dyn StorageFile> = driver.open(&path, FileMode::CreateNew).await?;
  let expected: Vec<u8> = vec![42; 1024 * 1024];
  let mut operation: crate::FileFuture<'_, ()> = file.write_all_at(0, expected.clone());

  //
  //
  let poll: std::task::Poll<io::Result<()>> = std::future::poll_fn(|context: &mut std::task::Context<'_>| std::task::Poll::Ready(operation.as_mut().poll(context))).await;
  drop(operation);
  if let std::task::Poll::Ready(result) = poll { result?; }
  file.sync_all().await?;
  let actual: Vec<u8> = file.read_exact_at(0, vec![0; expected.len()]).await?;
  //
  //

  assert_eq!(actual, expected);
  Ok(())
}

/// Проверяет совместную запись с разных дескрипторов без общего указателя позиции.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn write_all_at__uses_independent_offsets_across_handles() -> io::Result<()> {

  let driver: LinuxFileSystem = match LinuxFileSystem::new() {
    Ok(driver) => driver,
    Err(error) if std::env::var_os("DB7_REQUIRE_IO_URING").is_none() => {
      eprintln!("io_uring unavailable; native driver test skipped: {error}");
      return Ok(());
    }
    Err(error) => return Err(error),
  };
  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let path: PathBuf = directory.path().join("data");
  let first: Box<dyn StorageFile> = driver.open(&path, FileMode::CreateNew).await?;
  let second: Box<dyn StorageFile> = driver.open(&path, FileMode::ReadWrite).await?;

  //
  //
  let (left, right): (io::Result<()>, io::Result<()>) = tokio::join!(first.write_all_at(0, b"abc".to_vec()), second.write_all_at(3, b"def".to_vec()));
  left?;
  right?;
  let bytes: Vec<u8> = first.read_exact_at(0, vec![0; 6]).await?;
  //
  //

  assert_eq!(bytes, b"abcdef");
  Ok(())
}

/// Проверяет пробуждение задачи, ожидающей дескриптор при остановке файлового драйвера.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn lock_gate__reports_driver_shutdown_while_waiting() -> io::Result<()> {

  let system: LinuxFileSystem = match LinuxFileSystem::new() {
    Ok(system) => system,
    Err(error) if std::env::var_os("DB7_REQUIRE_IO_URING").is_none() => {
      eprintln!("io_uring unavailable; native driver test skipped: {error}");
      return Ok(());
    }
    Err(error) => return Err(error),
  };
  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let path: PathBuf = directory.path().join("data");
  let raw: std::fs::File = std::fs::File::create(&path)?;
  let file: LinuxAsyncFile = LinuxAsyncFile { file: std::sync::Arc::new(raw), path, driver: system.driver.clone(), gate: std::sync::Arc::new(async_lock::Mutex::new(())) };
  let held: async_lock::MutexGuardArc<()> = file.gate.lock_arc().await;
  let mut operation: crate::FileFuture<'_, Vec<u8>> = file.read_exact_at(0, vec![0; 1]);
  let poll: std::task::Poll<io::Result<Vec<u8>>> = std::future::poll_fn(|context: &mut std::task::Context<'_>| std::task::Poll::Ready(operation.as_mut().poll(context))).await;

  //
  //
  system.driver.close_for_tests();
  let error: io::Error = operation.await.unwrap_err();
  drop(held);
  //
  //

  assert!(poll.is_pending());
  assert_eq!(error.kind(), io::ErrorKind::Other);
  let detail: &db7_err::DbError = db7_err::find_db_error(&error).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::FileIoDriverStopped);
  assert!(detail.parameters().contains(&db7_err::ErrorParameter::Path { name: "path", value: file.path.clone() }));
  assert!(detail.parameters().contains(&db7_err::ErrorParameter::Unsigned { name: "offset", value: 0 }));
  assert!(detail.parameters().contains(&db7_err::ErrorParameter::Unsigned { name: "size", value: 1 }));
  Ok(())
}

/// Проверяет завершение числа одновременных запросов, превышающего размер очереди драйвера.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn write_all_at__handles_more_requests_than_queue_capacity() -> io::Result<()> {

  let system: LinuxFileSystem = match LinuxFileSystem::new() {
    Ok(system) => system,
    Err(error) if std::env::var_os("DB7_REQUIRE_IO_URING").is_none() => {
      eprintln!("io_uring unavailable; native driver test skipped: {error}");
      return Ok(());
    }
    Err(error) => return Err(error),
  };
  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let path: PathBuf = directory.path().join("data");
  let reader: Box<dyn StorageFile> = system.open(&path, FileMode::CreateNew).await?;
  let mut files: Vec<std::sync::Arc<dyn StorageFile>> = Vec::new();
  for _ in 0..96 {
    files.push(std::sync::Arc::from(system.open(&path, FileMode::ReadWrite).await?));
  }

  //
  //
  let mut tasks: Vec<tokio::task::JoinHandle<io::Result<()>>> = Vec::new();
  for (index, file) in files.into_iter().enumerate() {
    tasks.push(tokio::spawn(async move { file.write_all_at(index as u64, vec![index as u8]).await }));
  }
  for task in tasks {
    task.await.unwrap()?;
  }
  let bytes: Vec<u8> = reader.read_exact_at(0, vec![0; 96]).await?;
  //
  //

  let expected: Vec<u8> = (0..96).collect();
  assert_eq!(bytes, expected);
  Ok(())
}
