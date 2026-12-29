//! Реализация файлового хранилища через операционную систему.
//!
//! Доступ по смещению сериализует работу с общим указателем позиции открытого файла.

use db7_err::p;

use std::{
  ffi::OsString,
  fs::{self, File, OpenOptions},
  io::{self, Read, Seek, SeekFrom, Write},
  path::{Path, PathBuf},
  sync::Mutex,
};

use crate::FileMode;
use crate::blocking_storage::{SyncFileSystem, SyncStorageFile};

/// Файловая система операционной системы.
pub(crate) struct BlockingFileSystem;

/// Дескриптор ОС с блокировкой для операций, использующих общий указатель позиции.
#[rustfmt::skip]
struct OsFile {

  /// Файл, открытый с запрошенными правами доступа.
  file: Mutex<File>,

  /// Путь, по которому был открыт файл; используется в диагностике ошибок.
  path: PathBuf,
}

impl SyncFileSystem for BlockingFileSystem {
  fn canonicalize_directory(&self, path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path).map_err(|error: io::Error| db7_err::with_path(p!(BsE6IufKDN), error, path))
  }

  fn read_dir_names(&self, directory: &Path) -> io::Result<Vec<OsString>> {
    fs::read_dir(directory).map_err(|error: io::Error| db7_err::with_path(p!(E5zBTflKGn), error, directory))?
                           .map(|entry: io::Result<fs::DirEntry>| {
                             entry.map_err(|error: io::Error| db7_err::with_path(p!(pCR5oXwHXH), error, directory))
                                  .map(|entry: fs::DirEntry| entry.file_name())
                           })
                           .collect()
  }

  fn open(&self, path: &Path, mode: FileMode) -> io::Result<Box<dyn SyncStorageFile>> {
    let mut options: OpenOptions = OpenOptions::new();
    match mode {
      FileMode::Read => options.read(true),
      FileMode::Write => options.write(true),
      FileMode::ReadWrite => options.read(true)
                                    .write(true),
      FileMode::CreateIfMissing => options.write(true)
                                          .create(true),
      FileMode::CreateNew => options.read(true)
                                    .write(true)
                                    .create_new(true),
    };
    Ok(Box::new(OsFile { file: Mutex::new(options.open(path)
                                                 .map_err(|error: io::Error| db7_err::with_path(p!(c9xODbckw1), error, path))?),
                         path: path.to_path_buf() }))
  }

  fn sync_directory(&self, directory: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(directory).map_err(|error: io::Error| db7_err::with_path(p!(lSQKY0Uag1), error, directory))?
                         .sync_all()
                         .map_err(|error: io::Error| db7_err::with_path(p!(zuua1yNohj), error, directory))?;
    #[cfg(not(unix))]
    let _ = directory;
    Ok(())
  }
}

impl SyncStorageFile for OsFile {
  fn size_bytes(&self) -> io::Result<u64> {
    Ok(self.file
           .lock()
           .unwrap()
           .metadata()
           .map_err(|error: io::Error| db7_err::with_path(p!(lMAQX02gMW), error, &self.path))?
           .len())
  }

  fn set_len(&self, len: u64) -> io::Result<()> {
    self.file
        .lock()
        .unwrap()
        .set_len(len)
        .map_err(|error: io::Error| {
          db7_err::with_parameter(db7_err::with_path(p!(IH80TbwH4R), error, &self.path),
                                  db7_err::ErrorParameter::Unsigned { name: "length", value: len })
        })
  }

  fn read_exact_at(&self, offset: u64, bytes: &mut [u8]) -> io::Result<()> {
    let mut file: std::sync::MutexGuard<'_, File> = self.file
                                                        .lock()
                                                        .unwrap();
    file.seek(SeekFrom::Start(offset))
        .map_err(|error: io::Error| file_io_error(p!(smirN8jJAc), error, &self.path, offset, bytes.len()))?;
    file.read_exact(bytes)
        .map_err(|error: io::Error| file_io_error(p!(fw2ZuoO0P4), error, &self.path, offset, bytes.len()))
  }

  fn write_all_at(&self, offset: u64, bytes: &[u8]) -> io::Result<()> {
    let mut file: std::sync::MutexGuard<'_, File> = self.file
                                                        .lock()
                                                        .unwrap();
    file.seek(SeekFrom::Start(offset))
        .map_err(|error: io::Error| file_io_error(p!(vyRTGUKEHS), error, &self.path, offset, bytes.len()))?;
    file.write_all(bytes)
        .map_err(|error: io::Error| file_io_error(p!(SJFXjjuIaX), error, &self.path, offset, bytes.len()))
  }

  fn sync_data(&self) -> io::Result<()> {
    self.file
        .lock()
        .unwrap()
        .sync_data()
        .map_err(|error: io::Error| db7_err::with_path(p!(nQAb70l2Ms), error, &self.path))
  }

  fn sync_all(&self) -> io::Result<()> {
    self.file
        .lock()
        .unwrap()
        .sync_all()
        .map_err(|error: io::Error| db7_err::with_path(p!(ptrPaFuV9u), error, &self.path))
  }

  fn try_lock(&self) -> io::Result<()> {
    self.file
        .lock()
        .unwrap()
        .try_lock()
        .map_err(|error: std::fs::TryLockError| db7_err::with_path(p!(Ot98X3AaWZ), io::Error::from(error), &self.path))
  }
}

fn file_io_error(place_id: db7_err::PlaceId, error: io::Error, path: &Path, offset: u64, size: usize) -> io::Error {
  db7_err::with_parameters(db7_err::with_path(place_id, error, path),
                           [db7_err::ErrorParameter::Unsigned { name: "offset", value: offset },
                            db7_err::ErrorParameter::Unsigned { name: "size", value: size as u64 }])
}

#[cfg(test)]
#[path = "file_system_aatst.rs"]
mod tests;
