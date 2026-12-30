//! Проверка и восстановление списков свободных сегментов.
//!
//! Проверяет нумерацию и размеры файлов, читает заголовки сегментов и при необходимости перестраивает цепочку свободных сегментов.

use db7_err::{
  err_free_list_offset, err_free_list_offset_2, err_gap_in_segment_file_numbering, err_invalid_segment_file_index,
  err_invalid_segment_file_length, err_segment_count_overflow, err_segment_file_index_is_not_canonical, err_with_path, p,
};

use std::{
  collections::{BTreeMap, HashSet},
  io,
  path::Path,
};

use db7_fs::{FileMode, FileSystem, StorageFile};

use crate::{DataLineMeta, SegmentHeader_DATA, SegmentIndex, SegmentState, segment::index_width};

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
pub(crate) fn file_indices(file_system: &dyn FileSystem, directory: &Path, prefix: &str) -> io::Result<Vec<u64>> {
  //
  let mut files: Vec<u64> = Vec::new();
  let names: Vec<std::ffi::OsString> = file_system
    .read_dir_names(directory)
    .map_err(|error: io::Error| err_with_path(p!(xsnUX5tAQf), error, directory))?;

  for name in names {
    let Some(suffix): Option<&str> = name.to_str().and_then(|name: &str| name.strip_prefix(prefix)) else {
      continue;
    };

    if suffix.is_empty() || !suffix.bytes().all(|byte: u8| byte.is_ascii_digit()) {
      continue;
    }

    let index: u64 = suffix.parse::<u64>().map_err(|error: std::num::ParseIntError| {
      err_invalid_segment_file_index(p!(F84nAB6vTx), io::Error::new(io::ErrorKind::InvalidData, error), directory.join(&name))
    })?;

    if suffix != index.to_string() {
      return Err(err_segment_file_index_is_not_canonical(p!(moX1tvUqDo), directory.join(&name)));
    }

    files.push(index);
  }

  files.sort_unstable();

  if let Some((expected, actual)) = files
    .iter()
    .copied()
    .enumerate()
    .find(|(index, file): &(usize, u64)| *file != *index as u64)
  {
    return Err(err_gap_in_segment_file_numbering(p!(lPRRA2ajI8), directory.to_path_buf(), prefix.to_owned(), expected as u64, actual));
  }
  Ok(files)
}

/// Проверяет файлы и заголовки сегментов набора в `directory` по префиксу имени `prefix`.
/// `meta` задаёт размеры и число сегментов на файл, `head` — сохранённую голову списка.
/// При повреждении цепочки перестраивает её по свободным сегментам и возвращает новую голову.
/// Вызывающая сторона сохраняет голову в метаданных. Ошибки чтения и записи передаются ей.
pub(crate) fn scan(
  file_system: &dyn FileSystem,
  directory: &Path,
  prefix: &str,
  meta: DataLineMeta,
  head: Option<SegmentIndex>,
) -> io::Result<SetState> {
  //
  let files: Vec<u64> = file_indices(file_system, directory, prefix)?;
  let size: u64 = u64::from(meta.segment_size_bytes);
  let per_file: u64 = u64::from(meta.segment_count_on_file);
  let width: usize = index_width(size as usize);
  let mut header_bytes: Vec<u8> = vec![0; usize::from(meta.segment_header_size_bytes)];
  let mut free: BTreeMap<u64, Option<SegmentIndex>> = BTreeMap::new();
  let mut count: u64 = 0u64;

  for file_index in &files {
    let path: std::path::PathBuf = directory.join(format!("{prefix}{file_index}"));
    let file: Box<dyn StorageFile> = file_system
      .open(&path, FileMode::Read)
      .map_err(|error: io::Error| err_with_path(p!(BmFxR1qfx7), error, &path))?;
    let file_size: u64 = file
      .size_bytes()
      .map_err(|error: io::Error| err_with_path(p!(cTko5aaDM0), error, &path))?;
    let segments: u64 = file_size / size;
    if !file_size.is_multiple_of(size) || segments > per_file || (Some(file_index) != files.last() && segments != per_file) {
      return Err(err_invalid_segment_file_length(p!(Qug9S4lfTJ), path, file_size, size, per_file));
    }
    for slot in 0..segments {
      file
        .read_exact_at(slot * size, &mut header_bytes)
        .map_err(|error: io::Error| err_free_list_offset_2(p!(x0OebKtXjb), error, &path, slot * size))?;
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
      count = count
        .checked_add(1)
        .ok_or_else(|| err_segment_count_overflow(p!(iPv7lPV5yX), count))?;
    }
  }

  let head: Option<SegmentIndex> = if valid_chain(head, &free) {
    head
  } else {
    let mut rebuilt_head: Option<SegmentIndex> = None;
    for index in free.keys().copied() {
      let path: std::path::PathBuf = directory.join(format!("{prefix}{}", index / per_file));
      let file: Box<dyn StorageFile> = file_system
        .open(&path, FileMode::Write)
        .map_err(|error: io::Error| err_with_path(p!(JCzL2BQy2L), error, &path))?;
      SegmentHeader_DATA { state: SegmentState::Free { next_free_segment: rebuilt_head }, tuple_count: 0 }.write(&mut header_bytes, width);
      file
        .write_all_at((index % per_file) * size, &header_bytes)
        .map_err(|error: io::Error| err_free_list_offset(p!(TLVhuLCE4A), error, &path, (index % per_file) * size))?;
      file
        .sync_data()
        .map_err(|error: io::Error| err_with_path(p!(keJhktcchO), error, &path))?;
      rebuilt_head = Some(SegmentIndex(index));
    }
    rebuilt_head
  };
  Ok(SetState { head, count })
}

fn valid_chain(head: Option<SegmentIndex>, free: &BTreeMap<u64, Option<SegmentIndex>>) -> bool {
  //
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
