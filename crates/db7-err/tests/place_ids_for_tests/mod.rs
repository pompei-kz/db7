//! Поиск литералов PlaceId в исходных файлах workspace.

use std::{
  collections::HashMap,
  fs, io,
  path::{Path, PathBuf},
};

pub fn collect(directory: &Path, ids: &mut HashMap<String, PathBuf>) -> io::Result<()> {
  for entry in fs::read_dir(directory)? {
    let entry: fs::DirEntry = entry?;
    let path: PathBuf = entry.path();
    if entry.file_type()?.is_dir() {
      collect(&path, ids)?;
    } else if path.extension().is_some_and(|extension: &std::ffi::OsStr| extension == "rs") {
      let source: String = fs::read_to_string(&path)?;
      let marker: &str = concat!("p", "!(");
      for suffix in source.split(marker).skip(1) {
        let id: &str = suffix.split(')').next().unwrap().trim();
        assert!(
          id.len() == 10 && id.bytes().all(|byte: u8| byte.is_ascii_alphanumeric()),
          "invalid PlaceId {id} in {}",
          path.display()
        );
        let previous: Option<PathBuf> = ids.insert(id.to_owned(), path.clone());
        assert!(
          previous.is_none(),
          "duplicate PlaceId {id} in {} and {}",
          previous.unwrap().display(),
          path.display()
        );
      }
    }
  }
  Ok(())
}
