//! Проверки выбора и использования асинхронной файловой системы ОС.
//!
//! Проверяет файловые операции при выбранном нативном или резервном механизме.

use std::{io, path::PathBuf};

use crate::{FileMode, FileSystem, OsFileSystem, StorageFile};

/// Проверяет создание, запись и чтение при любом выбранном механизме ОС.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn new__selects_a_working_file_system() -> io::Result<()> {

  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let path: PathBuf = directory.path().join("data");
  let file_system: OsFileSystem = OsFileSystem::new();
  let file: Box<dyn StorageFile> = file_system.open(&path, FileMode::CreateNew).await?;

  //
  //
  file.write_all_at(0, b"data".to_vec()).await?;
  let bytes: Vec<u8> = file.read_exact_at(0, vec![0; 4]).await?;
  //
  //

  assert_eq!(bytes, b"data");
  Ok(())
}
