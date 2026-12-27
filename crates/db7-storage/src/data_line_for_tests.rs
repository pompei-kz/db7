//! Вспомогательные параметры линии данных для тестов.
//!
//! Задаёт небольшие сегменты и короткие сегментные файлы для проверки адресации.

use crate::LineOptions;

pub(super) fn options() -> LineOptions {
  LineOptions {
    segment_size_bytes: 1024,
    segment_count_on_file: 2,
  }
}
