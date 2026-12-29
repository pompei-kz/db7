//! Проверка и восстановление списков свободных сегментов.
//!
//! Проверяет нумерацию и размеры файлов, читает заголовки сегментов и при необходимости перестраивает цепочку свободных сегментов.

use db7_err::p;

use std::{
  collections::{BTreeMap, HashSet},
  io,
  path::Path,
};

use db7_fs::{FileMode, FileSystem, StorageFile};

use crate::{
  DataLineMeta, SegmentHeader_DATA, SegmentIndex, SegmentState,
  segment::{index_width, invalid},
};

/// Состояние одного набора сегментных файлов, необходимое для выделения и освобождения сегментов.
#[derive(Clone, Copy, Default)]
#[rustfmt::skip]
pub(crate) struct SetState {

  /// Голова списка свободных сегментов этого набора. Для пустого списка — `None`.
  pub(crate) head: Option<SegmentIndex>,

  /// Число сегментов в файлах набора, включая свободные.
  pub(crate) count: u64,
}

/// Возвращает отсортированные номера файлов набора в каталоге `directory`.
/// `prefix` — часть имени до номера, включая последнюю точку.
/// Возвращает ошибку при пропуске номера, неверной записи числа или сбое чтения каталога.
#[rustfmt::skip]
pub(crate) async fn file_indices(file_system: &dyn FileSystem, directory: &Path, prefix: &str) -> io::Result<Vec<u64>> {

  let mut files: Vec<u64> = Vec::new();
  let names: Vec<std::ffi::OsString> = file_system.read_dir_names(directory).await
                                                  .map_err(|error: io::Error| db7_err::with_path(p!(xsnUX5tAQf), error, directory))?;

  for name in names {
    let Some(suffix): Option<&str> = name.to_str()
                                         .and_then(|name: &str| name.strip_prefix(prefix))
    else {
      continue;
    };

    if suffix.is_empty()
       || !suffix.bytes()
                 .all(|byte: u8| byte.is_ascii_digit())
    {
      continue;
    }

    let index: u64 = suffix.parse::<u64>()
                           .map_err(|error: std::num::ParseIntError| {
                             db7_err::with_parameter(db7_err::reclassify(p!(F84nAB6vTx),
                                                                         db7_err::ErrorCode::InvalidSegmentFileIndex,
                                                                         io::ErrorKind::InvalidData,
                                                                         "invalid segment file index",
                                                                         io::Error::new(io::ErrorKind::InvalidData, error)),
                                                     db7_err::ErrorParameter::Path { name: "path", value: directory.join(&name) })
                           })?;

    if suffix != index.to_string() {
      return Err(db7_err::with_parameter(invalid(p!(moX1tvUqDo),
                                                 db7_err::ErrorCode::SegmentFileIndexIsNotCanonical,
                                                 "segment file index is not canonical"),
                                         db7_err::ErrorParameter::Path { name: "path", value: directory.join(&name) }));
    }

    files.push(index);
  }

  files.sort_unstable();

  if let Some((expected, actual)) = files.iter()
                                         .copied()
                                         .enumerate()
                                         .find(|(index, file): &(usize, u64)| *file != *index as u64)
  {
    return Err(db7_err::with_parameters(invalid(p!(lPRRA2ajI8),
                                                db7_err::ErrorCode::GapInSegmentFileNumbering,
                                                "gap in segment file numbering"),
                                        [db7_err::ErrorParameter::Path { name: "directory", value: directory.to_path_buf() },
                                         db7_err::ErrorParameter::Text { name: "prefix", value: prefix.to_owned() },
                                         db7_err::ErrorParameter::Unsigned { name: "expected_index", value: expected as u64 },
                                         db7_err::ErrorParameter::Unsigned { name: "actual_index", value: actual }]));
  }
  Ok(files)
}

/// Проверяет файлы и заголовки сегментов набора в `directory` по префиксу имени `prefix`.
/// `meta` задаёт размеры и число сегментов на файл, `head` — сохранённую голову списка.
/// При повреждении цепочки перестраивает её по свободным сегментам и возвращает новую голову.
/// Вызывающая сторона сохраняет голову в метаданных. Ошибки чтения и записи передаются ей.
#[rustfmt::skip]
pub(crate) async fn scan(file_system: &dyn FileSystem,
                   directory: &Path,
                   prefix: &str,
                   meta: DataLineMeta,
                   head: Option<SegmentIndex>)
                   -> io::Result<SetState> {

  let files: Vec<u64> = file_indices(file_system, directory, prefix).await?;
  let size: u64 = u64::from(meta.segment_size_bytes);
  let per_file: u64 = u64::from(meta.segment_count_on_file);
  let width: usize = index_width(size as usize);
  let mut header_bytes: Vec<u8> = vec![0; usize::from(meta.segment_header_size_bytes)];
  let mut free: BTreeMap<u64, Option<SegmentIndex>> = BTreeMap::new();
  let mut count: u64 = 0u64;

  for file_index in &files {
    let path: std::path::PathBuf = directory.join(format!("{prefix}{file_index}"));
    let file: Box<dyn StorageFile> = file_system.open(&path, FileMode::Read).await
                                                .map_err(|error: io::Error| db7_err::with_path(p!(BmFxR1qfx7), error, &path))?;
    let file_size: u64 = file.size_bytes().await
                             .map_err(|error: io::Error| db7_err::with_path(p!(cTko5aaDM0), error, &path))?;
    let segments: u64 = file_size / size;
    if !file_size.is_multiple_of(size) || segments > per_file || (Some(file_index) != files.last() && segments != per_file) {
      return Err(db7_err::with_parameters(invalid(p!(Qug9S4lfTJ),
                                                  db7_err::ErrorCode::InvalidSegmentFileLength,
                                                  "invalid segment file length"),
                                          [db7_err::ErrorParameter::Path { name: "path", value: path },
                                           db7_err::ErrorParameter::Unsigned { name: "file_size", value: file_size },
                                           db7_err::ErrorParameter::Unsigned { name: "segment_size", value: size },
                                           db7_err::ErrorParameter::Unsigned { name: "segments_per_file", value: per_file }]));
    }
    for slot in 0..segments {
      header_bytes = file.read_exact_at(slot * size, header_bytes).await
          .map_err(|error: io::Error| {
            db7_err::with_parameters(db7_err::with_path(p!(x0OebKtXjb), error, &path),
                                     [db7_err::ErrorParameter::Unsigned { name: "offset", value: slot * size }])
          })?;
      let header: SegmentHeader_DATA = SegmentHeader_DATA::decode(&header_bytes, width).map_err(|error: io::Error| {
                                                                                         db7_err::with_parameters(
          error,
          [
            db7_err::ErrorParameter::Path { name: "path", value: path.clone() },
            db7_err::ErrorParameter::Unsigned { name: "offset", value: slot * size },
          ],
        )
                                                                                       })?;
      if let SegmentState::Free { next_free_segment } = header.state {
        free.insert(count, next_free_segment);
      }
      count = count.checked_add(1)
                   .ok_or_else(|| {
                     db7_err::with_parameter(invalid(p!(iPv7lPV5yX), db7_err::ErrorCode::SegmentCountOverflow, "segment count overflow"),
                                             db7_err::ErrorParameter::Unsigned { name: "segment_count", value: count })
                   })?;
    }
  }

  let head: Option<SegmentIndex> = if valid_chain(head, &free) {
    head
  } else {
    let mut rebuilt_head: Option<SegmentIndex> = None;
    for index in free.keys().copied() {
      let path: std::path::PathBuf = directory.join(format!("{prefix}{}", index / per_file));
      let file: Box<dyn StorageFile> = file_system.open(&path, FileMode::Write).await
                                                  .map_err(|error: io::Error| db7_err::with_path(p!(JCzL2BQy2L), error, &path))?;
      SegmentHeader_DATA { state: SegmentState::Free { next_free_segment: rebuilt_head }, tuple_count: 0 }.write(&mut header_bytes, width);
      file.write_all_at((index % per_file) * size, header_bytes.clone()).await
          .map_err(|error: io::Error| {
            db7_err::with_parameters(db7_err::with_path(p!(TLVhuLCE4A), error, &path),
                                     [db7_err::ErrorParameter::Unsigned { name: "offset", value: (index % per_file) * size }])
          })?;
      file.sync_data().await
          .map_err(|error: io::Error| db7_err::with_path(p!(keJhktcchO), error, &path))?;
      rebuilt_head = Some(SegmentIndex(index));
    }
    rebuilt_head
  };
  Ok(SetState { head, count })
}

fn valid_chain(head: Option<SegmentIndex>, free: &BTreeMap<u64, Option<SegmentIndex>>) -> bool {
  let mut visited: HashSet<u64> = HashSet::new();
  let mut next: Option<SegmentIndex> = head;
  while let Some(index) = next {
    if !visited.insert(index.0) {
      return false;
    }
    let Some(link): Option<&Option<SegmentIndex>> = free.get(&index.0) else {
      return false;
    };
    next = *link;
  }
  visited.len() == free.len()
}
