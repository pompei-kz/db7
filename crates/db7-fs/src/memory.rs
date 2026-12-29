//! Файловая система в памяти для тестов.
//!
//! Имитирует один каталог. Открытые дескрипторы разделяют данные и состояние блокировки файла, включая случай переименования.

use db7_err::p;

use std::{
  collections::HashMap,
  ffi::{OsStr, OsString},
  io,
  path::{Path, PathBuf},
  sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
  },
};

use super::blocking_storage::{SyncFileSystem, SyncStorageFile};
use crate::FileMode;

/// Независимая файловая система с одним каталогом хранилища и файлами в памяти.
#[derive(Default)]
#[rustfmt::skip]
pub struct MemoryFileSystem {

  /// Записи каталога. Открытые дескрипторы сохраняют общий буфер даже при смене имени файла.
  files: Mutex<HashMap<OsString, Arc<FileContents>>>,
}

/// Содержимое файла, общее для всех его дескрипторов.
#[derive(Default)]
#[rustfmt::skip]
struct FileContents {

  /// Данные файла.
  bytes: Mutex<Vec<u8>>,

  /// Признак монопольной блокировки файла одним из дескрипторов.
  locked: AtomicBool,
}

/// Открытый дескриптор файла в памяти.
#[rustfmt::skip]
struct MemoryFile {

  /// Общие данные и блокировка файла.
  contents: Arc<FileContents>,

  /// Путь открытия файла для диагностики ошибок дескриптора.
  path: PathBuf,

  /// Разрешено ли чтение.
  readable: bool,

  /// Разрешена ли запись.
  writable: bool,

  /// Удерживает ли этот дескриптор монопольную блокировку.
  owns_lock: AtomicBool,
}

impl MemoryFileSystem {
  /// Возвращает путь к существующему каталогу тестового хранилища.
  pub fn directory(&self) -> &Path {
    #[cfg(windows)]
    return Path::new(r"C:\storage");
    #[cfg(not(windows))]
    Path::new("/storage")
  }

  /// Возвращает содержимое файла целиком.
  pub fn read(&self, path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let file: Box<dyn SyncStorageFile> = self.open(path.as_ref(), FileMode::Read)?;
    let mut bytes: Vec<u8> = vec![0; file.size_bytes()? as usize];
    file.read_exact_at(0, &mut bytes)?;
    Ok(bytes)
  }

  /// Создаёт файл или заменяет его содержимое.
  pub fn write(&self, path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let file: Box<dyn SyncStorageFile> = self.open(path.as_ref(), FileMode::CreateIfMissing)?;
    file.set_len(0)?;
    file.write_all_at(0, bytes.as_ref())
  }

  /// Переносит запись каталога, сохраняя открытые дескрипторы файла.
  pub fn rename(&self, from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    let from_path: &Path = from.as_ref();
    let from: &OsStr = self.file_name(from_path)?;
    let to: OsString = self.file_name(to.as_ref())?
                           .to_owned();
    let mut files: std::sync::MutexGuard<'_, HashMap<OsString, Arc<FileContents>>> = self.files
                                                                                         .lock()
                                                                                         .unwrap();
    let contents: Arc<FileContents> = files.remove(from)
                                           .ok_or_else(|| db7_err::with_path(p!(qoh635fLvA), io::ErrorKind::NotFound.into(), from_path))?;
    files.insert(to, contents);
    Ok(())
  }

  fn file_name<'a>(&self, path: &'a Path) -> io::Result<&'a OsStr> {
    self.canonicalize_directory(path.parent()
                                    .ok_or_else(|| db7_err::with_path(p!(MsJ8d9Nsqn), io::ErrorKind::NotFound.into(), path))?)?;
    path.file_name()
        .ok_or_else(|| db7_err::with_path(p!(koOqeVoaOQ), io::ErrorKind::InvalidInput.into(), path))
  }
}

impl SyncFileSystem for MemoryFileSystem {
  fn canonicalize_directory(&self, path: &Path) -> io::Result<PathBuf> {
    if path == self.directory() {
      Ok(self.directory()
             .to_path_buf())
    } else {
      Err(db7_err::with_path(p!(PhlFKqGTgn), io::ErrorKind::NotFound.into(), path))
    }
  }

  fn read_dir_names(&self, directory: &Path) -> io::Result<Vec<OsString>> {
    self.canonicalize_directory(directory)?;
    Ok(self.files
           .lock()
           .unwrap()
           .keys()
           .cloned()
           .collect())
  }

  fn open(&self, path: &Path, mode: FileMode) -> io::Result<Box<dyn SyncStorageFile>> {
    let name: &OsStr = self.file_name(path)?;
    let mut files: std::sync::MutexGuard<'_, HashMap<OsString, Arc<FileContents>>> = self.files
                                                                                         .lock()
                                                                                         .unwrap();
    if matches!(mode, FileMode::CreateNew) && files.contains_key(name) {
      return Err(db7_err::with_path(p!(ujSUbIWRxg), io::ErrorKind::AlreadyExists.into(), path));
    }
    let contents: Arc<FileContents> = match mode {
      FileMode::CreateIfMissing | FileMode::CreateNew => files.entry(name.to_owned())
                                                              .or_default()
                                                              .clone(),
      _ => files.get(name)
                .ok_or_else(|| db7_err::with_path(p!(MhDhJuUUkk), io::ErrorKind::NotFound.into(), path))?
                .clone(),
    };
    Ok(Box::new(MemoryFile { contents,
                             path: path.to_path_buf(),
                             readable: matches!(mode, FileMode::Read | FileMode::ReadWrite | FileMode::CreateNew),
                             writable: !matches!(mode, FileMode::Read),
                             owns_lock: AtomicBool::new(false) }))
  }

  fn sync_directory(&self, directory: &Path) -> io::Result<()> {
    self.canonicalize_directory(directory)
        .map(|_: PathBuf| ())
  }
}

impl SyncStorageFile for MemoryFile {
  fn size_bytes(&self) -> io::Result<u64> {
    Ok(self.contents
           .bytes
           .lock()
           .unwrap()
           .len() as u64)
  }

  fn set_len(&self, len: u64) -> io::Result<()> {
    if !self.writable {
      return Err(db7_err::with_parameter(db7_err::with_path(p!(cba91nbHiX), io::ErrorKind::PermissionDenied.into(), &self.path),
                                         db7_err::ErrorParameter::Unsigned { name: "length", value: len }));
    }
    let len: usize = usize::try_from(len).map_err(|error: std::num::TryFromIntError| {
                                           db7_err::with_parameters(db7_err::new(p!(rGCDEj5LHT),
                                                                                 db7_err::ErrorCode::IntegerConversionFailed,
                                                                                 io::ErrorKind::InvalidInput,
                                                                                 error),
                                                                    [db7_err::ErrorParameter::Path { name: "path",
                                                                                                     value: self.path
                                                                                                                .clone() },
                                                                     db7_err::ErrorParameter::Unsigned { name: "length", value: len }])
                                         })?;
    self.contents
        .bytes
        .lock()
        .unwrap()
        .resize(len, 0);
    Ok(())
  }

  fn read_exact_at(&self, offset: u64, bytes: &mut [u8]) -> io::Result<()> {
    if !self.readable {
      return Err(memory_io_error(p!(ZXGs5d0EG2),
                                 io::ErrorKind::PermissionDenied.into(),
                                 &self.path,
                                 offset,
                                 bytes.len()));
    }
    if bytes.is_empty() {
      return Ok(());
    }
    let offset: usize =
      usize::try_from(offset).map_err(|error: std::num::TryFromIntError| {
                               db7_err::with_parameters(db7_err::new(p!(mIWzNByM3G),
                                                                     db7_err::ErrorCode::IntegerConversionFailed,
                                                                     io::ErrorKind::UnexpectedEof,
                                                                     error),
                                                        [db7_err::ErrorParameter::Path { name: "path",
                                                                                         value: self.path
                                                                                                    .clone() },
                                                         db7_err::ErrorParameter::Unsigned { name: "offset", value: offset },
                                                         db7_err::ErrorParameter::Unsigned { name: "size", value: bytes.len() as u64 }])
                             })?;
    let data: std::sync::MutexGuard<'_, Vec<u8>> = self.contents
                                                       .bytes
                                                       .lock()
                                                       .unwrap();
    let tail: &[u8] = data.get(offset..)
                          .ok_or_else(|| {
                            memory_io_error(p!(xIGETFyi5e),
                                            io::ErrorKind::UnexpectedEof.into(),
                                            &self.path,
                                            offset as u64,
                                            bytes.len())
                          })?;
    bytes.copy_from_slice(tail.get(..bytes.len())
                              .ok_or_else(|| {
                                memory_io_error(p!(dC9abRosfa),
                                                io::ErrorKind::UnexpectedEof.into(),
                                                &self.path,
                                                offset as u64,
                                                bytes.len())
                              })?);
    Ok(())
  }

  fn write_all_at(&self, offset: u64, bytes: &[u8]) -> io::Result<()> {
    if !self.writable {
      return Err(memory_io_error(p!(dFSOWiQgAg),
                                 io::ErrorKind::PermissionDenied.into(),
                                 &self.path,
                                 offset,
                                 bytes.len()));
    }
    if bytes.is_empty() {
      return Ok(());
    }
    let offset: usize =
      usize::try_from(offset).map_err(|error: std::num::TryFromIntError| {
                               db7_err::with_parameters(db7_err::new(p!(Y4SE8dxvnD),
                                                                     db7_err::ErrorCode::IntegerConversionFailed,
                                                                     io::ErrorKind::InvalidInput,
                                                                     error),
                                                        [db7_err::ErrorParameter::Path { name: "path",
                                                                                         value: self.path
                                                                                                    .clone() },
                                                         db7_err::ErrorParameter::Unsigned { name: "offset", value: offset },
                                                         db7_err::ErrorParameter::Unsigned { name: "size", value: bytes.len() as u64 }])
                             })?;
    let end: usize = offset.checked_add(bytes.len())
                           .ok_or_else(|| {
                             memory_io_error(p!(LcBk2gtEHe),
                                             io::ErrorKind::InvalidInput.into(),
                                             &self.path,
                                             offset as u64,
                                             bytes.len())
                           })?;
    let mut data: std::sync::MutexGuard<'_, Vec<u8>> = self.contents
                                                           .bytes
                                                           .lock()
                                                           .unwrap();
    if end > data.len() {
      data.resize(end, 0);
    }
    data[offset..end].copy_from_slice(bytes);
    Ok(())
  }

  fn sync_data(&self) -> io::Result<()> {
    Ok(())
  }

  fn sync_all(&self) -> io::Result<()> {
    Ok(())
  }

  fn try_lock(&self) -> io::Result<()> {
    if self.owns_lock
           .load(Ordering::Acquire)
    {
      return Ok(());
    }
    self.contents
        .locked
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .map_err(|_: bool| db7_err::with_path(p!(qUVwhND4FZ), io::ErrorKind::WouldBlock.into(), &self.path))?;
    self.owns_lock
        .store(true, Ordering::Release);
    Ok(())
  }
}

fn memory_io_error(place_id: db7_err::PlaceId, error: io::Error, path: &Path, offset: u64, size: usize) -> io::Error {
  db7_err::with_parameters(db7_err::with_path(place_id, error, path),
                           [db7_err::ErrorParameter::Unsigned { name: "offset", value: offset },
                            db7_err::ErrorParameter::Unsigned { name: "size", value: size as u64 }])
}

impl Drop for MemoryFile {
  fn drop(&mut self) {
    if *self.owns_lock
            .get_mut()
    {
      self.contents
          .locked
          .store(false, Ordering::Release);
    }
  }
}

#[cfg(test)]
#[path = "memory_aatst.rs"]
mod tests;
