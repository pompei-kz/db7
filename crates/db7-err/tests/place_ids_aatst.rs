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
  support::collect(&root.join("tests"), &mut ids)?;
  //
  //

  assert!(!ids.is_empty());
  Ok(())
}

/// Проверяет поиск вызова среди токенов без совпадений в комментариях и строках.
#[test]
fn finds_macro_tokens_without_matching_comments_or_strings() {
  let source: &str = "// p!(ignored123)\nlet s = \"p!(ignored456)\"; let x = p ! (Ab12Cd34Ef);";
  let tokens: proc_macro2::TokenStream = source.parse()
                                               .unwrap();
  let mut ids: HashMap<String, PathBuf> = HashMap::new();

  //
  //
  support::collect_tokens(tokens, std::path::Path::new("example.rs"), &mut ids);
  //
  //

  assert_eq!(ids.len(), 1);
  assert!(ids.contains_key("Ab12Cd34Ef"));
}

/// Проверяет отказ при повторении идентификатора в двух вызовах макроса.
#[test]
fn rejects_duplicate_macro_ids() {
  let source: &str = "p!(Ab12Cd34Ef); p ! (Ab12Cd34Ef)";
  let tokens: proc_macro2::TokenStream = source.parse()
                                               .unwrap();
  let mut ids: HashMap<String, PathBuf> = HashMap::new();

  //
  //
  let result: std::thread::Result<()> =
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                               support::collect_tokens(tokens, std::path::Path::new("example.rs"), &mut ids);
                             }));
  //
  //

  assert!(result.is_err());
}
