//! Проверки формата метаданных БД в памяти.
//!
//! Покрывают размеры полей, префиксы UTF-8 и отказы при повреждении или конфликте имён.

use db7_fs::{FileSystem, MemoryFileSystem, StorageFile};

use crate::Database;

use super::*;

/// Проверяет начальные значения, сохранение префиксов UTF-8 и фиксированную раскладку.
#[tokio::test]
#[rustfmt::skip]
async fn stores_default_and_custom_prefixes() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let custom: DatabaseFilePrefixes = DatabaseFilePrefixes { transaction_prefix: "сделки".into(), wal_prefix: "журнал".into() };

  //
  //
  let defaults: Database = Database::new(fs.directory(), &fs).await?;
  Database::create(fs.directory(), custom.clone(), &fs).await?;
  let reopened: Database = Database::open(fs.directory(), &fs).await?;
  let bytes: Vec<u8> = fs.read(fs.directory()
                                 .join("db.meta"))?;
  //
  //

  assert_eq!(defaults.file_prefixes(), &DatabaseFilePrefixes::default());
  assert_eq!(reopened.file_prefixes(), &custom);

  assert_eq!(bytes.len(), 37);
  assert_eq!(&bytes[5..17], "сделки".as_bytes());
  assert_eq!(&bytes[17..21], &[0; 4]);
  assert_eq!(&bytes[21..33], "журнал".as_bytes());
  assert_eq!(&bytes[33..], &[0; 4]);
  Ok(())
}

/// Проверяет лимит в 15 байт, запрет разделителей и совпадающих префиксов.
#[tokio::test]
#[rustfmt::skip]
async fn rejects_oversize_and_colliding_prefixes() {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let collision: DatabaseFilePrefixes = DatabaseFilePrefixes { transaction_prefix: "журнал".into(), wal_prefix: "ЖУРНАЛ".into() };

  //
  //
  let max: io::Result<()> = DatabaseFilePrefixes { transaction_prefix: "аааааааz".into(), ..DatabaseFilePrefixes::default() }.validate();
  let too_long: io::Result<()> =
    DatabaseFilePrefixes { transaction_prefix: "аааааааа".into(), ..DatabaseFilePrefixes::default() }.validate();
  let separator: io::Result<()> = validate_file_prefix("tr/other");
  let conflicting: io::Result<Database> = Database::create(fs.directory(), collision, &fs).await;
  //
  //

  assert!(max.is_ok());
  let too_long: io::Error = too_long.unwrap_err();
  let detail: &db7_err::DbError = db7_err::find_db_error(&too_long).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::MetadataPrefixExceeds15Utf8Bytes);
  assert!(matches!(&detail.parameters()[0], db7_err::ErrorParameter::Text { name: "prefix", value } if value == "аааааааа"));
  let separator: io::Error = separator.unwrap_err();
  assert_eq!(db7_err::find_db_error(&separator).unwrap()
                                               .code(),
             db7_err::ErrorCode::InvalidDatabaseFilePrefix);
  let conflicting: io::Error = conflicting.err()
                                          .unwrap();
  assert_eq!(db7_err::find_db_error(&conflicting).unwrap()
                                                 .code(),
             db7_err::ErrorCode::DatabaseFilePrefixesCollide);
}

/// Проверяет, что поле без завершающего нуля считается повреждённым.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn open__rejects_prefix_without_terminator() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  Database::create(fs.directory(), DatabaseFilePrefixes::default(), &fs).await?;
  let path: std::path::PathBuf = fs.directory()
                                   .join("db.meta");
  let file: Box<dyn StorageFile> = fs.open(&path, FileMode::Write).await?;
  file.write_all_at(5, b"abcdefghijklmnop".to_vec()).await?;

  //
  //
  let error: Option<io::Error> = Database::open(fs.directory(), &fs).await.err()
                                                                    .map(io::Error::from);
  //
  //

  let error: io::Error = error.unwrap();
  assert_eq!(error.kind(), io::ErrorKind::InvalidData);
  let detail: &db7_err::DbError = db7_err::find_db_error(&error).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::InvalidDatabaseMetadata);
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Path { name: "path", value: path }));
  Ok(())
}

/// Проверяет сохранение неверного префикса, пути и причины при чтении повреждённых метаданных.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn open__reports_invalid_stored_prefix_and_path() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  Database::create(fs.directory(), DatabaseFilePrefixes::default(), &fs).await?;
  let path: std::path::PathBuf = fs.directory()
                                   .join("db.meta");
  let file: Box<dyn StorageFile> = fs.open(&path, FileMode::Write).await?;
  file.write_all_at(5, b"bad/name".to_vec()).await?;

  //
  //
  let error: crate::DatabaseOpenError = Database::open(fs.directory(), &fs).await.err()
                                                                           .unwrap();
  //
  //

  let detail: &db7_err::DbError = db7_err::find_db_error(&error).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::InvalidDatabaseMetadata);
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Path { name: "path", value: path }));
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Text { name: "prefix", value: "bad/name".into() }));
  assert!(std::error::Error::source(detail).is_some());
  Ok(())
}
