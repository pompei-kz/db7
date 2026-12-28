//! Проверяет уникальность идентификаторов мест во всём исходном коде workspace.

use std::{collections::HashMap, io, path::PathBuf};

#[path = "place_ids_for_tests/mod.rs"]
mod support;

/// Проверяет формат и уникальность идентификаторов в вызовах макроса в пакетах и исполняемом файле.
#[test]
fn place_ids_are_unique_in_workspace() -> io::Result<()> {
  let root: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
  let mut ids: HashMap<String, PathBuf> = HashMap::new();

  //
  //
  support::collect(&root.join("crates"), &mut ids)?;
  support::collect(&root.join("src"), &mut ids)?;
  //
  //

  assert!(!ids.is_empty());
  Ok(())
}
