//! Метаданные БД в файле db.meta.
//!
//! Хранит настроенные имена наборов WAL и транзакций в двух фиксированных полях UTF-8.

use db7_err::{
  err_database_file_prefixes_collide, err_database_meta_path, err_database_meta_path_2, err_invalid_database_file_prefix,
  err_invalid_database_metadata, err_invalid_database_metadata_2, err_metadata_prefix_exceeds15_utf8_bytes, err_with_path, p,
};

use std::{io, path::Path};

use db7_fs::{FileMode, FileSystem, StorageFile};

const HEADER: &[u8; 5] = b"DB7D\x01";
const FIELD_BYTES: usize = 16;
const META_BYTES: usize = size_of::<DatabaseMetaRecord_DATA>();
const _: () = assert!(META_BYTES == 37);

/// Фиксированный префикс метафайла БД.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct DatabaseMetaRecord_DATA {

  /// Сигнатура с версией формата.
  header: [u8; HEADER.len()],

  /// Префикс транзакций.
  transaction_prefix: [u8; FIELD_BYTES],

  /// Префикс WAL.
  wal_prefix: [u8; FIELD_BYTES],
}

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
    //
    Self { transaction_prefix: "tr".into(), wal_prefix: "WL".into() }
  }
}

impl DatabaseFilePrefixes {
  fn validate(&self) -> io::Result<()> {
    //
    for prefix in [&self.transaction_prefix, &self.wal_prefix] {
      validate_file_prefix(prefix)?;
      if prefix.len() >= FIELD_BYTES {
        return Err(err_metadata_prefix_exceeds15_utf8_bytes(p!(uAPUGnORrX), prefix.clone()));
      }
    }
    let transaction: String = self.transaction_prefix.to_lowercase();
    let wal: String = self.wal_prefix.to_lowercase();
    if transaction == wal || transaction == "db" || wal == "db" {
      return Err(err_database_file_prefixes_collide(p!(SOAl0dzB98), self.transaction_prefix.clone(), self.wal_prefix.clone()));
    }
    Ok(())
  }
}

/// Проверяет имя префикса файла БД. Допустимы буквы, цифры Unicode, дефис и подчёркивание.
pub fn validate_file_prefix(prefix: &str) -> io::Result<()> {
  //
  if prefix.is_empty()
    || !prefix
      .chars()
      .all(|character: char| character.is_alphanumeric() || matches!(character, '_' | '-'))
  {
    return Err(err_invalid_database_file_prefix(p!(XJIr2i4UGW), prefix.to_owned()));
  }
  Ok(())
}

pub(crate) fn write(root: &Path, fs: &dyn FileSystem, prefixes: &DatabaseFilePrefixes) -> io::Result<()> {
  //
  prefixes.validate()?;
  let record: DatabaseMetaRecord_DATA = DatabaseMetaRecord_DATA {
    header: *HEADER,
    transaction_prefix: encode_prefix(&prefixes.transaction_prefix),
    wal_prefix: encode_prefix(&prefixes.wal_prefix),
  };
  let metadata_path: std::path::PathBuf = root.join("db.meta");
  let file: Box<dyn StorageFile> = fs
    .open(&metadata_path, FileMode::CreateNew)
    .map_err(|error: io::Error| err_with_path(p!(YT6BBmfTVu), error, &metadata_path))?;
  file
    .write_all_at(0, bytemuck::bytes_of(&record))
    .map_err(|error: io::Error| err_with_path(p!(CblFmt165A), error, &metadata_path))?;
  file
    .sync_all()
    .map_err(|error: io::Error| err_with_path(p!(nuIr1TWeQf), error, &metadata_path))?;
  fs.sync_directory(root)
    .map_err(|error: io::Error| err_with_path(p!(N5XYxQofTJ), error, root))
}

pub(crate) fn read(root: &Path, fs: &dyn FileSystem) -> io::Result<DatabaseFilePrefixes> {
  //
  let metadata_path: std::path::PathBuf = root.join("db.meta");
  let file: Box<dyn StorageFile> = fs
    .open(&metadata_path, FileMode::Read)
    .map_err(|error: io::Error| err_with_path(p!(mrEponhAWr), error, &metadata_path))?;
  let mut bytes: [u8; META_BYTES] = [0; META_BYTES];
  if file
    .size_bytes()
    .map_err(|error: io::Error| err_with_path(p!(LFt6jq1ZES), error, &metadata_path))?
    < META_BYTES as u64
  {
    return Err(err_database_meta_path_2(p!(KO0o6OmFKg), metadata_path));
  }
  file
    .read_exact_at(0, &mut bytes)
    .map_err(|error: io::Error| err_with_path(p!(jbF3JQ3XE7), error, &metadata_path))?;
  let record: DatabaseMetaRecord_DATA = bytemuck::pod_read_unaligned(&bytes);
  if &record.header != HEADER {
    return Err(err_database_meta_path(p!(RpAg6dRixs), metadata_path));
  }
  let prefixes: DatabaseFilePrefixes = DatabaseFilePrefixes {
    transaction_prefix: decode(&record.transaction_prefix).map_err(|error: io::Error| {
      db7_err::with_parameter(error, db7_err::ErrorParameter::Path { name: "path", value: metadata_path.clone() })
    })?,
    wal_prefix: decode(&record.wal_prefix).map_err(|error: io::Error| {
      db7_err::with_parameter(error, db7_err::ErrorParameter::Path { name: "path", value: metadata_path.clone() })
    })?,
  };
  prefixes
    .validate()
    .map_err(|error: io::Error| err_invalid_database_metadata_2(p!(fknwtF6gzX), error, metadata_path))?;
  Ok(prefixes)
}

fn encode_prefix(prefix: &str) -> [u8; FIELD_BYTES] {
  //
  let mut field: [u8; FIELD_BYTES] = [0; FIELD_BYTES];
  field[..prefix.len()].copy_from_slice(prefix.as_bytes());
  field
}

fn decode(bytes: &[u8]) -> io::Result<String> {
  //
  let end: usize = bytes
    .iter()
    .position(|&byte: &u8| byte == 0)
    .ok_or_else(|| err_invalid_database_metadata(p!(uK29Qh7Rtf)))?;
  if bytes[end..].iter().any(|&byte: &u8| byte != 0) {
    return Err(err_invalid_database_metadata(p!(WWqNrLWYl5)));
  }
  Ok(
    std::str::from_utf8(&bytes[..end])
      .map_err(|_: std::str::Utf8Error| err_invalid_database_metadata(p!(GMYpakK4AI)))?
      .to_owned(),
  )
}

#[cfg(test)]
#[path = "database_meta_aatst.rs"]
mod tests;
