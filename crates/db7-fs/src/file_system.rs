//! Реализация файлового хранилища через операционную систему.
//!
//! Доступ по смещению сериализует работу с общим указателем позиции открытого файла.

use std::{
  ffi::OsString,
  fs::{self, File, OpenOptions},
  io::{self, Read, Seek, SeekFrom, Write},
  path::{Path, PathBuf},
  sync::Mutex,
};

use crate::aa_storage::{FileMode, FileSystem, StorageFile};

/// Файловая система операционной системы.
pub struct OsFileSystem;

/// Дескриптор ОС с блокировкой для операций, использующих общий указатель позиции.
#[rustfmt::skip]
struct OsFile {

  /// Файл, открытый с запрошенными правами доступа.
  file: Mutex<File>,
}

impl FileSystem for OsFileSystem {
  fn canonicalize_directory(&self, path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path)
  }

  fn read_dir_names(&self, directory: &Path) -> io::Result<Vec<OsString>> {
    fs::read_dir(directory)?
      .map(|entry: io::Result<fs::DirEntry>| entry.map(|entry: fs::DirEntry| entry.file_name()))
      .collect()
  }

  fn open(&self, path: &Path, mode: FileMode) -> io::Result<Box<dyn StorageFile>> {
    let mut options: OpenOptions = OpenOptions::new();
    match mode {
      FileMode::Read => options.read(true),
      FileMode::Write => options.write(true),
      FileMode::ReadWrite => options.read(true).write(true),
      FileMode::CreateIfMissing => options.write(true).create(true),
      FileMode::CreateNew => options.read(true).write(true).create_new(true),
    };
    Ok(Box::new(OsFile {
      file: Mutex::new(options.open(path)?),
    }))
  }

  fn sync_directory(&self, directory: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(directory)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = directory;
    Ok(())
  }
}

impl StorageFile for OsFile {
  fn size_bytes(&self) -> io::Result<u64> {
    Ok(self.file.lock().unwrap().metadata()?.len())
  }

  fn set_len(&self, len: u64) -> io::Result<()> {
    self.file.lock().unwrap().set_len(len)
  }

  fn read_exact_at(&self, offset: u64, bytes: &mut [u8]) -> io::Result<()> {
    let mut file: std::sync::MutexGuard<'_, File> = self.file.lock().unwrap();
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(bytes)
  }

  fn write_all_at(&self, offset: u64, bytes: &[u8]) -> io::Result<()> {
    let mut file: std::sync::MutexGuard<'_, File> = self.file.lock().unwrap();
    file.seek(SeekFrom::Start(offset))?;
    file.write_all(bytes)
  }

  fn sync_data(&self) -> io::Result<()> {
    self.file.lock().unwrap().sync_data()
  }

  fn sync_all(&self) -> io::Result<()> {
    self.file.lock().unwrap().sync_all()
  }

  fn try_lock(&self) -> io::Result<()> {
    self.file.lock().unwrap().try_lock().map_err(io::Error::from)
  }
}

#[cfg(test)]
#[path = "file_system_aatst.rs"]
mod tests;
