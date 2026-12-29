//! Файловая система с некорректной канонизацией для проверки диагностики БД.

use db7_fs::{FileMode, FileSystem, StorageFile};
use std::{
  ffi::OsString,
  io,
  path::{Path, PathBuf},
};

pub(super) struct RelativeRootFileSystem;

impl FileSystem for RelativeRootFileSystem {
  fn canonicalize_directory(&self, _: &Path) -> io::Result<PathBuf> {
    //
    Ok(PathBuf::from("relative/root"))
  }

  fn read_dir_names(&self, _: &Path) -> io::Result<Vec<OsString>> {
    //
    unreachable!()
  }

  fn open(&self, _: &Path, _: FileMode) -> io::Result<Box<dyn StorageFile>> {
    //
    unreachable!()
  }

  fn sync_directory(&self, _: &Path) -> io::Result<()> {
    //
    unreachable!()
  }
}
