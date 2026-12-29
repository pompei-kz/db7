//! Файловая система с некорректной канонизацией для проверки диагностики БД.

use db7_fs::{FileFuture, FileMode, FileSystem, StorageFile};
use std::{
  ffi::OsString,
  path::{Path, PathBuf},
};

pub(super) struct RelativeRootFileSystem;

impl FileSystem for RelativeRootFileSystem {
  #[rustfmt::skip]
  fn canonicalize_directory<'a>(&'a self, _: &'a Path) -> FileFuture<'a, PathBuf> {

    Box::pin(async { Ok(PathBuf::from("relative/root")) })
  }

  #[rustfmt::skip]
  fn read_dir_names<'a>(&'a self, _: &'a Path) -> FileFuture<'a, Vec<OsString>> {

    unreachable!()
  }

  #[rustfmt::skip]
  fn open<'a>(&'a self, _: &'a Path, _: FileMode) -> FileFuture<'a, Box<dyn StorageFile>> {

    unreachable!()
  }

  #[rustfmt::skip]
  fn sync_directory<'a>(&'a self, _: &'a Path) -> FileFuture<'a, ()> {

    unreachable!()
  }
}
