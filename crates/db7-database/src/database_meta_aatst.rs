//! Проверки формата метаданных БД в памяти.
//!
//! Покрывают размеры полей, префиксы UTF-8 и отказы при повреждении или конфликте имён.

use db7_fs::MemoryFileSystem;

use crate::Database;

use super::*;

/// Проверяет начальные значения, сохранение префиксов UTF-8 и фиксированную раскладку.
#[test]
fn stores_default_and_custom_prefixes() -> io::Result<()> {
  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let custom: DatabaseFilePrefixes = DatabaseFilePrefixes {
    transaction_prefix: "сделки".into(),
    wal_prefix: "журнал".into(),
  };

  //
  //
  let defaults: Database = Database::new(fs.directory(), &fs)?;
  Database::create(fs.directory(), custom.clone(), &fs)?;
  let reopened: Database = Database::open(fs.directory(), &fs)?;
  let bytes: Vec<u8> = fs.read(fs.directory().join("db.meta"))?;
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
#[test]
fn rejects_oversize_and_colliding_prefixes() {
  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let collision: DatabaseFilePrefixes = DatabaseFilePrefixes {
    transaction_prefix: "журнал".into(),
    wal_prefix: "ЖУРНАЛ".into(),
  };

  //
  //
  let max: io::Result<()> = DatabaseFilePrefixes {
    transaction_prefix: "аааааааz".into(),
    ..DatabaseFilePrefixes::default()
  }
  .validate();
  let too_long: io::Result<()> = DatabaseFilePrefixes {
    transaction_prefix: "аааааааа".into(),
    ..DatabaseFilePrefixes::default()
  }
  .validate();
  let separator: io::Result<()> = validate_file_prefix("tr/other");
  let conflicting: io::Result<Database> = Database::create(fs.directory(), collision, &fs);
  //
  //

  assert!(max.is_ok());
  assert!(too_long.is_err());
  assert!(separator.is_err());
  assert!(conflicting.is_err());
}

/// Проверяет, что поле без завершающего нуля считается повреждённым.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn open__rejects_prefix_without_terminator() -> io::Result<()> {
  let fs: MemoryFileSystem = MemoryFileSystem::default();
  Database::create(fs.directory(), DatabaseFilePrefixes::default(), &fs)?;
  let path: std::path::PathBuf = fs.directory().join("db.meta");
  let file: Box<dyn StorageFile> = fs.open(&path, FileMode::Write)?;
  file.write_all_at(5, b"abcdefghijklmnop")?;

  //
  //
  let error: Option<io::Error> = Database::open(fs.directory(), &fs).err().map(io::Error::from);
  //
  //

  assert_eq!(error.map(|error: io::Error| error.kind()), Some(io::ErrorKind::InvalidData));
  Ok(())
}
