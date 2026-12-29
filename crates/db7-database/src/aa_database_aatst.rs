//! Проверки открытия параметров БД с резервными стандартными значениями.

use db7_fs::{FileMode, FileSystem, MemoryFileSystem, StorageFile};
use std::{io, path::PathBuf};

use super::*;

#[path = "aa_database_for_tests.rs"]
mod support;

/// Проверяет код и оба пути при относительном результате канонизации корня БД.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn new__reports_nonabsolute_database_root_with_parameters() {
  let fs: support::RelativeRootFileSystem = support::RelativeRootFileSystem;
  let requested: &std::path::Path = std::path::Path::new("/requested");

  //
  //
  let error: io::Error = Database::new(requested, &fs).err()
                                                      .unwrap();
  let opened: DatabaseOpenError = Database::open(requested, &fs).err()
                                                                .unwrap();
  //
  //

  assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
  let detail: &db7_err::DbError = db7_err::find_db_error(&error).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::DatabaseRootMustBeAbsolute);
  assert_eq!(detail.code()
                   .number(),
             1);
  assert!(matches!(&detail.parameters()[0], db7_err::ErrorParameter::Path { name: "path", value } if value == std::path::Path::new("relative/root")));
  assert!(matches!(&detail.parameters()[1], db7_err::ErrorParameter::Path { name: "requested_path", value } if value == requested));
  assert!(error.to_string()
               .contains("[1] database root must be absolute"));
  assert!(error.to_string()
               .contains("relative/root"));
  assert_eq!(opened.to_string(), error.to_string());
  assert_eq!(db7_err::find_db_error(&opened).unwrap()
                                            .code(),
             detail.code());
}

/// Проверяет различение отсутствующего каталога и отсутствующих метаданных.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn open__distinguishes_missing_root_and_metadata() {
  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let missing_root: PathBuf = fs.directory()
                                .join("missing");

  //
  //
  let root_error: Option<DatabaseOpenError> = Database::open(&missing_root, &fs).err();
  let metadata_error: Option<DatabaseOpenError> = Database::open(fs.directory(), &fs).err();
  let fallback_error: Option<io::Error> = Database::open_or_new(&missing_root, &fs).err();
  //
  //

  assert!(matches!(root_error, Some(DatabaseOpenError::RootNotFound(_, _))));
  assert!(matches!(metadata_error, Some(DatabaseOpenError::MetadataNotFound(_, _))));
  assert_eq!(db7_err::find_db_error(root_error.as_ref()
                                              .unwrap()).unwrap()
                                                        .code(),
             db7_err::ErrorCode::DatabaseRootNotFound);
  assert_eq!(db7_err::find_db_error(metadata_error.as_ref()
                                                  .unwrap()).unwrap()
                                                            .code(),
             db7_err::ErrorCode::DatabaseMetadataNotFound);
  let root_message: String = root_error.unwrap()
                                       .to_string();
  let metadata_message: String = metadata_error.unwrap()
                                               .to_string();
  assert_eq!(&root_message[10..14], " :: ");
  assert_eq!(&metadata_message[10..14], " :: ");
  assert_eq!(root_message.matches(" :: ")
                         .count(),
             1);
  assert_eq!(metadata_message.matches(" :: ")
                             .count(),
             1);
  assert_ne!(&root_message[..10], &metadata_message[..10]);
  let fallback_error: io::Error = fallback_error.unwrap();
  assert_eq!(fallback_error.to_string(), root_message);
  assert!(matches!(fallback_error.get_ref()
                                 .unwrap()
                                 .downcast_ref::<DatabaseOpenError>(),
                   Some(DatabaseOpenError::RootNotFound(_, _))));
}

/// Проверяет стандартные параметры при отсутствии метаданных и чтение сохранённых префиксов.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn open_or_new__uses_defaults_or_saved_prefixes() -> io::Result<()> {
  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let custom: DatabaseFilePrefixes = DatabaseFilePrefixes { transaction_prefix: "transactions".into(), wal_prefix: "journal".into() };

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
  let path: PathBuf = fs.directory()
                        .join("db.meta");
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
