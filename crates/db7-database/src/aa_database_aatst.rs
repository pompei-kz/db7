//! Проверки открытия параметров БД с резервными стандартными значениями.

use db7_fs::{FileMode, FileSystem, MemoryFileSystem, StorageFile};
use std::{io, path::PathBuf};

use super::*;

/// Проверяет различение отсутствующего каталога и отсутствующих метаданных.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn open__distinguishes_missing_root_and_metadata() {
  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let missing_root: PathBuf = fs.directory().join("missing");

  //
  //
  let root_error: Option<DatabaseOpenError> = Database::open(&missing_root, &fs).err();
  let metadata_error: Option<DatabaseOpenError> = Database::open(fs.directory(), &fs).err();
  let fallback_error: Option<io::Error> = Database::open_or_new(&missing_root, &fs).err();
  //
  //

  assert!(matches!(root_error, Some(DatabaseOpenError::RootNotFound(_, _))));
  assert!(matches!(metadata_error, Some(DatabaseOpenError::MetadataNotFound(_, _))));
  let root_message: String = root_error.unwrap().to_string();
  let metadata_message: String = metadata_error.unwrap().to_string();
  assert_eq!(&root_message[10..14], " :: ");
  assert_eq!(&metadata_message[10..14], " :: ");
  assert_ne!(&root_message[..10], &metadata_message[..10]);
  let fallback_error: io::Error = fallback_error.unwrap();
  assert_eq!(fallback_error.to_string(), root_message);
  assert!(matches!(
    fallback_error.get_ref().unwrap().downcast_ref::<DatabaseOpenError>(),
    Some(DatabaseOpenError::RootNotFound(_, _))
  ));
}

/// Проверяет стандартные параметры при отсутствии метаданных и чтение сохранённых префиксов.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn open_or_new__uses_defaults_or_saved_prefixes() -> io::Result<()> {
  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let custom: DatabaseFilePrefixes = DatabaseFilePrefixes {
    transaction_prefix: "transactions".into(),
    wal_prefix: "journal".into(),
  };

  //
  //
  let defaults: Database = Database::open_or_new(fs.directory(), &fs)?;
  Database::create(fs.directory(), custom.clone(), &fs)?;
  let saved: Database = Database::open_or_new(fs.directory(), &fs)?;
  //
  //

  assert_eq!(defaults.file_prefixes(), &DatabaseFilePrefixes::default());
  assert_eq!(saved.file_prefixes(), &custom);
  Ok(())
}

/// Проверяет, что повреждённые метаданные не заменяются стандартными параметрами.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn open_or_new__propagates_invalid_metadata() -> io::Result<()> {
  let fs: MemoryFileSystem = MemoryFileSystem::default();
  Database::create(fs.directory(), DatabaseFilePrefixes::default(), &fs)?;
  let path: PathBuf = fs.directory().join("db.meta");
  let file: Box<dyn StorageFile> = fs.open(&path, FileMode::Write)?;
  file.write_all_at(5, b"abcdefghijklmnop")?;

  //
  //
  let error: Option<io::Error> = Database::open_or_new(fs.directory(), &fs).err();
  //
  //

  assert_eq!(error.map(|error: io::Error| error.kind()), Some(io::ErrorKind::InvalidData));
  Ok(())
}
