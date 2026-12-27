//! Проверка и восстановление списков свободных сегментов.
//!
//! Проверяет нумерацию и размеры файлов, читает заголовки сегментов и при необходимости перестраивает цепочку свободных сегментов.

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
pub(crate) fn file_indices(file_system: &dyn FileSystem, directory: &Path, prefix: &str) -> io::Result<Vec<u64>> {
  let mut files: Vec<u64> = Vec::new();

  for name in file_system.read_dir_names(directory)? {
    let Some(suffix): Option<&str> = name.to_str().and_then(|name: &str| name.strip_prefix(prefix)) else {
      continue;
    };
    if suffix.is_empty() || !suffix.bytes().all(|byte: u8| byte.is_ascii_digit()) {
      continue;
    }
    let index: u64 = suffix
      .parse::<u64>()
      .map_err(|_: std::num::ParseIntError| invalid("invalid segment file index"))?;
    if suffix != index.to_string() {
      return Err(invalid("segment file index is not canonical"));
    }
    files.push(index);
  }
  files.sort_unstable();
  if files.iter().enumerate().any(|(i, &file): (usize, &u64)| file != i as u64) {
    return Err(invalid("gap in segment file numbering"));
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
  let files: Vec<u64> = file_indices(file_system, directory, prefix)?;
  let size: u64 = u64::from(meta.segment_size_bytes);
  let per_file: u64 = u64::from(meta.segment_count_on_file);
  let width: usize = index_width(size as usize);
  let mut header_bytes: Vec<u8> = vec![0; usize::from(meta.segment_header_size_bytes)];
  let mut free: BTreeMap<u64, Option<SegmentIndex>> = BTreeMap::new();
  let mut count: u64 = 0u64;

  for file_index in &files {
    let file: Box<dyn StorageFile> = file_system.open(&directory.join(format!("{prefix}{file_index}")), FileMode::Read)?;
    let file_size: u64 = file.size_bytes()?;
    let segments: u64 = file_size / size;
    if !file_size.is_multiple_of(size) || segments > per_file || (Some(file_index) != files.last() && segments != per_file) {
      return Err(invalid("invalid segment file length"));
    }
    for slot in 0..segments {
      file.read_exact_at(slot * size, &mut header_bytes)?;
      if let SegmentState::Free { next_free_segment } = SegmentHeader_DATA::decode(&header_bytes, width)?.state {
        free.insert(count, next_free_segment);
      }
      count = count.checked_add(1).ok_or_else(|| invalid("segment count overflow"))?;
    }
  }

  let head: Option<SegmentIndex> = if valid_chain(head, &free) {
    head
  } else {
    let mut rebuilt_head: Option<SegmentIndex> = None;
    for index in free.keys().copied() {
      let file: Box<dyn StorageFile> = file_system.open(&directory.join(format!("{prefix}{}", index / per_file)), FileMode::Write)?;
      SegmentHeader_DATA {
        state: SegmentState::Free {
          next_free_segment: rebuilt_head,
        },
        tuple_count: 0,
      }
      .write(&mut header_bytes, width);
      file.write_all_at((index % per_file) * size, &header_bytes)?;
      file.sync_data()?;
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
