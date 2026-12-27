//! Метаданные БД в файле db.meta.
//!
//! Хранит настроенные имена наборов WAL и транзакций в двух фиксированных полях UTF-8.

use std::{io, path::Path};

use db7_fs::{FileMode, FileSystem, StorageFile};

const HEADER: &[u8; 5] = b"DB7D\x01";
const FIELD_BYTES: usize = 16;
const META_BYTES: usize = HEADER.len() + 2 * FIELD_BYTES;

/// Префиксы файлов WAL и хранилища транзакций.
#[derive(Clone, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub struct DatabaseFilePrefixes {

  /// Префикс файлов транзакций.
  pub transaction_prefix: String,

  /// Префикс файлов WAL.
  pub wal_prefix: String,
}

impl Default for DatabaseFilePrefixes {
  fn default() -> Self {
    Self {
      transaction_prefix: "tr".into(),
      wal_prefix: "WL".into(),
    }
  }
}

impl DatabaseFilePrefixes {
  fn validate(&self) -> io::Result<()> {
    for prefix in [&self.transaction_prefix, &self.wal_prefix] {
      validate_file_prefix(prefix)?;
      if prefix.len() >= FIELD_BYTES {
        return Err(io::Error::new(
          io::ErrorKind::InvalidInput,
          "metadata prefix exceeds 15 UTF-8 bytes",
        ));
      }
    }
    let transaction: String = self.transaction_prefix.to_lowercase();
    let wal: String = self.wal_prefix.to_lowercase();
    if transaction == wal || transaction == "db" || wal == "db" {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "database file prefixes collide"));
    }
    Ok(())
  }
}

/// Проверяет имя префикса файла БД. Допустимы буквы, цифры Unicode, дефис и подчёркивание.
pub fn validate_file_prefix(prefix: &str) -> io::Result<()> {
  if prefix.is_empty()
    || !prefix
      .chars()
      .all(|character: char| character.is_alphanumeric() || matches!(character, '_' | '-'))
  {
    return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid database file prefix"));
  }
  Ok(())
}

pub(crate) fn write(root: &Path, fs: &dyn FileSystem, prefixes: &DatabaseFilePrefixes) -> io::Result<()> {
  prefixes.validate()?;
  let mut bytes: [u8; META_BYTES] = [0; META_BYTES];
  bytes[..HEADER.len()].copy_from_slice(HEADER);
  let start: usize = HEADER.len();
  bytes[start..start + prefixes.transaction_prefix.len()].copy_from_slice(prefixes.transaction_prefix.as_bytes());
  let start: usize = start + FIELD_BYTES;
  bytes[start..start + prefixes.wal_prefix.len()].copy_from_slice(prefixes.wal_prefix.as_bytes());

  let file: Box<dyn StorageFile> = fs.open(&root.join("db.meta"), FileMode::CreateNew)?;
  file.write_all_at(0, &bytes)?;
  file.sync_all()?;
  fs.sync_directory(root)
}

pub(crate) fn read(root: &Path, fs: &dyn FileSystem) -> io::Result<DatabaseFilePrefixes> {
  let file: Box<dyn StorageFile> = fs.open(&root.join("db.meta"), FileMode::Read)?;
  let mut bytes: [u8; META_BYTES] = [0; META_BYTES];
  if file.size_bytes()? < META_BYTES as u64 {
    return Err(invalid());
  }
  file.read_exact_at(0, &mut bytes)?;
  if &bytes[..HEADER.len()] != HEADER {
    return Err(invalid());
  }
  let middle: usize = HEADER.len() + FIELD_BYTES;
  let prefixes: DatabaseFilePrefixes = DatabaseFilePrefixes {
    transaction_prefix: decode(&bytes[HEADER.len()..middle])?,
    wal_prefix: decode(&bytes[middle..])?,
  };
  prefixes.validate().map_err(|_: io::Error| invalid())?;
  Ok(prefixes)
}

fn decode(bytes: &[u8]) -> io::Result<String> {
  let end: usize = bytes.iter().position(|&byte: &u8| byte == 0).ok_or_else(invalid)?;
  if bytes[end..].iter().any(|&byte: &u8| byte != 0) {
    return Err(invalid());
  }
  Ok(
    std::str::from_utf8(&bytes[..end])
      .map_err(|_: std::str::Utf8Error| invalid())?
      .to_owned(),
  )
}

fn invalid() -> io::Error {
  io::Error::new(io::ErrorKind::InvalidData, "invalid database metadata")
}

#[cfg(test)]
#[path = "database_meta_aatst.rs"]
mod tests;
