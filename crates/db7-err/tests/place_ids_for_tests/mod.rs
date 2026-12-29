//! Поиск вызовов макроса идентификатора в исходных файлах workspace.

use proc_macro2::{TokenStream, TokenTree};
use std::{
  collections::HashMap,
  fs, io,
  path::{Path, PathBuf},
};

pub fn collect(directory: &Path, ids: &mut HashMap<String, PathBuf>) -> io::Result<()> {
  for entry in fs::read_dir(directory)? {
    let entry: fs::DirEntry = entry?;
    let path: PathBuf = entry.path();
    if entry.file_type()?
            .is_dir()
    {
      collect(&path, ids)?;
    } else if path.extension()
                  .is_some_and(|extension: &std::ffi::OsStr| extension == "rs")
    {
      let source: String = fs::read_to_string(&path)?;
      let tokens: TokenStream = source.parse()
                                      .map_err(|error: proc_macro2::LexError| io::Error::other(error.to_string()))?;
      collect_tokens(tokens, &path, ids);
    }
  }
  Ok(())
}

pub fn collect_tokens(tokens: TokenStream, path: &Path, ids: &mut HashMap<String, PathBuf>) {
  let tokens: Vec<TokenTree> = tokens.into_iter()
                                     .collect();
  let mut index: usize = 0;
  while index < tokens.len() {
    if let (Some(TokenTree::Ident(name)), Some(TokenTree::Punct(bang)), Some(TokenTree::Group(arguments))) =
      (tokens.get(index), tokens.get(index + 1), tokens.get(index + 2))
       && name == "p"
       && bang.as_char() == '!'
    {
      let id: String = arguments.stream()
                                .to_string();
      assert!(id.len() == 10
              && id.bytes()
                   .all(|byte: u8| byte.is_ascii_alphanumeric()),
              "invalid PlaceId {id} in {}",
              path.display());
      let previous: Option<PathBuf> = ids.insert(id.clone(), path.to_path_buf());
      assert!(previous.is_none(),
              "duplicate PlaceId {id} in {} and {}",
              previous.unwrap()
                      .display(),
              path.display());
      index += 3;
      continue;
    }
    if let TokenTree::Group(group) = &tokens[index] {
      collect_tokens(group.stream(), path, ids);
    }
    index += 1;
  }
}
