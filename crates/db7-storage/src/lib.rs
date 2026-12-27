//! Хранилище линий данных и физических таблиц.
//!
//! Предоставляет операции с сегментами, переиспользует свободные сегменты и работает с их содержимым через зеркало кеширования.

mod aa_data_line;
mod data_line;
mod data_line_physical_table;
mod free_list;
mod segment;
mod versioned_table;

pub use aa_data_line::{DataLineLayout, DataLineMeta, LineOptions};
pub use data_line::DataLine;
pub use data_line_physical_table::{PhysicalTable, PhysicalTableLayout, PhysicalTableSegmentSet};
pub use db7_segment_cache_mirror::SegmentCacheMirror;
pub use segment::{Segment, SegmentHeader, SegmentIndex, SegmentState};
pub use versioned_table::{RowVersionHeader, RowVersionRef, VersionedTable};
