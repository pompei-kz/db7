//! Зеркало Кеширования Сегментов для совместного использования модулями БД.

mod segment_cache_mirror;

pub use segment_cache_mirror::{Pin, SegmentCacheMirror, SegmentKey};
