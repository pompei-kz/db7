//! Метаданные БД в файле db.meta.
//!
//! Хранит настроенные имена наборов WAL и транзакций в двух фиксированных полях UTF-8.

use db7_err::p;

use std::{io, path::Path};

use db7_fs::FileMode;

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
    Self { transaction_prefix: "tr".into(), wal_prefix: "WL".into() }
  }
}

impl DatabaseFilePrefixes {
  fn validate(&self) -> io::Result<()> {
    for prefix in [&self.transaction_prefix, &self.wal_prefix] {
      validate_file_prefix(prefix)?;
      if prefix.len() >= FIELD_BYTES {
        return Err(db7_err::with_parameter(db7_err::new(p!(uAPUGnORrX),
                                                        db7_err::ErrorCode::MetadataPrefixExceeds15Utf8Bytes,
                                                        io::ErrorKind::InvalidInput,
                                                        "metadata prefix exceeds 15 UTF-8 bytes"),
                                           db7_err::ErrorParameter::Text { name: "prefix", value: prefix.clone() }));
      }
    }
    let transaction: String = self.transaction_prefix
                                  .to_lowercase();
    let wal: String = self.wal_prefix
                          .to_lowercase();
    if transaction == wal || transaction == "db" || wal == "db" {
      return Err(db7_err::with_parameter(db7_err::with_parameter(db7_err::new(p!(SOAl0dzB98),
                                                                              db7_err::ErrorCode::DatabaseFilePrefixesCollide,
                                                                              io::ErrorKind::InvalidInput,
                                                                              "database file prefixes collide"),
                                                                 db7_err::ErrorParameter::Text { name: "transaction_prefix",
                                                                                                 value: self.transaction_prefix
                                                                                                            .clone() }),
                                         db7_err::ErrorParameter::Text { name: "wal_prefix",
                                                                         value: self.wal_prefix
                                                                                    .clone() }));
    }
    Ok(())
  }
}

/// Проверяет имя префикса файла БД. Допустимы буквы, цифры Unicode, дефис и подчёркивание.
pub fn validate_file_prefix(prefix: &str) -> io::Result<()> {
  if prefix.is_empty()
     || !prefix.chars()
               .all(|character: char| character.is_alphanumeric() || matches!(character, '_' | '-'))
  {
    return Err(db7_err::with_parameter(db7_err::new(p!(XJIr2i4UGW),
                                                    db7_err::ErrorCode::InvalidDatabaseFilePrefix,
                                                    io::ErrorKind::InvalidInput,
                                                    "invalid database file prefix"),
                                       db7_err::ErrorParameter::Text { name: "prefix", value: prefix.to_owned() }));
  }
  Ok(())
}

#[rustfmt::skip]
pub(crate) async fn write(root: &Path, fs: &dyn db7_fs::FileSystem, prefixes: &DatabaseFilePrefixes) -> io::Result<()> {

  prefixes.validate()?;
  let record: DatabaseMetaRecord_DATA = DatabaseMetaRecord_DATA { header: *HEADER,
                                                                  transaction_prefix: encode_prefix(&prefixes.transaction_prefix),
                                                                  wal_prefix: encode_prefix(&prefixes.wal_prefix) };
  let metadata_path: std::path::PathBuf = root.join("db.meta");
  let file: Box<dyn db7_fs::StorageFile> = fs.open(&metadata_path, FileMode::CreateNew)
                                                   .await
                                                   .map_err(|error: io::Error| db7_err::with_path(p!(MCsBptbuRL), error, &metadata_path))?;

  file.write_all_at(0, bytemuck::bytes_of(&record).to_vec())
      .await
      .map_err(|error: io::Error| db7_err::with_path(p!(1TozF0Kpkv), error, &metadata_path))?;
  file.sync_all().await.map_err(|error: io::Error| db7_err::with_path(p!(qdU0T94Y8P), error, &metadata_path))?;

  fs.sync_directory(root).await.map_err(|error: io::Error| db7_err::with_path(p!(Oq6uinzMQc), error, root))
}

#[rustfmt::skip]
pub(crate) async fn read(root: &Path, fs: &dyn db7_fs::FileSystem) -> io::Result<DatabaseFilePrefixes> {

  let metadata_path: std::path::PathBuf = root.join("db.meta");
  let file: Box<dyn db7_fs::StorageFile> = fs.open(&metadata_path, FileMode::Read)
                                                   .await
                                                   .map_err(|error: io::Error| db7_err::with_path(p!(sF0QF2o3sS), error, &metadata_path))?;
  let size: u64 = file.size_bytes().await.map_err(|error: io::Error| db7_err::with_path(p!(Vgk4LFymF7), error, &metadata_path))?;

  if size < META_BYTES as u64 {
    return Err(db7_err::with_parameter(invalid(p!(Pio7byhe48)),
                                       db7_err::ErrorParameter::Path { name: "path", value: metadata_path }));
  }
  let bytes: Vec<u8> = file.read_exact_at(0, vec![0; META_BYTES])
                           .await
                           .map_err(|error: io::Error| db7_err::with_path(p!(kvfxuZFQbC), error, &metadata_path))?;
  let record: DatabaseMetaRecord_DATA = bytemuck::pod_read_unaligned(&bytes);
  if &record.header != HEADER {
    return Err(db7_err::with_parameter(invalid(p!(7TJkNQnBjf)),
                                       db7_err::ErrorParameter::Path { name: "path", value: metadata_path }));
  }
  let prefixes: DatabaseFilePrefixes =
    DatabaseFilePrefixes { transaction_prefix: decode(&record.transaction_prefix).map_err(|error: io::Error| {
                                                 db7_err::with_parameter(error,
                                                                         db7_err::ErrorParameter::Path { name: "path",
                                                                                                         value: metadata_path.clone() })
                                               })?,
                           wal_prefix: decode(&record.wal_prefix).map_err(|error: io::Error| {
                                         db7_err::with_parameter(error,
                                                                 db7_err::ErrorParameter::Path { name: "path",
                                                                                                 value: metadata_path.clone() })
                                       })? };
  prefixes.validate()
          .map_err(|error: io::Error| {
            db7_err::with_parameter(db7_err::reclassify(p!(tTjZ0NtFKv),
                                                        db7_err::ErrorCode::InvalidDatabaseMetadata,
                                                        io::ErrorKind::InvalidData,
                                                        "invalid database metadata",
                                                        error),
                                    db7_err::ErrorParameter::Path { name: "path", value: metadata_path })
          })?;
  Ok(prefixes)
}

fn encode_prefix(prefix: &str) -> [u8; FIELD_BYTES] {
  let mut field: [u8; FIELD_BYTES] = [0; FIELD_BYTES];
  field[..prefix.len()].copy_from_slice(prefix.as_bytes());
  field
}

fn decode(bytes: &[u8]) -> io::Result<String> {
  let end: usize = bytes.iter()
                        .position(|&byte: &u8| byte == 0)
                        .ok_or_else(|| invalid(p!(uK29Qh7Rtf)))?;
  if bytes[end..].iter()
                 .any(|&byte: &u8| byte != 0)
  {
    return Err(invalid(p!(WWqNrLWYl5)));
  }
  Ok(std::str::from_utf8(&bytes[..end]).map_err(|_: std::str::Utf8Error| invalid(p!(GMYpakK4AI)))?
                                       .to_owned())
}

fn invalid(place_id: db7_err::PlaceId) -> io::Error {
  db7_err::new(place_id,
               db7_err::ErrorCode::InvalidDatabaseMetadata,
               io::ErrorKind::InvalidData,
               "invalid database metadata")
}

#[cfg(test)]
#[path = "database_meta_aatst.rs"]
mod tests;
