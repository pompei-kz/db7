//! Зеркало кеширования сегментов для совместного использования модулями БД.
//!
//! Предоставляет ключи сегментов и дескрипторы, удерживающие загруженные данные в пределах бюджета памяти.

mod aa_segment_key;
mod segment_cache_mirror;

pub use aa_segment_key::SegmentKey;
pub use segment_cache_mirror::{Pin, SegmentCacheMirror};
