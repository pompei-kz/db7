//! Вспомогательные ключи для тестов зеркала сегментов.
//!
//! Привязывает смещение к общему файлу и идентификатору линии.

use std::path::PathBuf;

use crate::SegmentKey;

pub(super) fn key(offset: u64) -> SegmentKey {
  SegmentKey {
    line: 0,
    path: PathBuf::from("segments"),
    offset,
  }
}
