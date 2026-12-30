//! Хранилище линий данных и физических таблиц.
//!
//! Предоставляет операции с сегментами, переиспользует свободные сегменты и работает с их содержимым через зеркало кеширования.

mod aa_data_line;
mod aa_table_schema;
mod aa_tuple;
mod data_line;
mod data_line_physical_table;
mod free_list;
mod segment;

pub use aa_data_line::{DataLineId, DataLineLayout, DataLineMeta, LineOptions};
pub use aa_table_schema::{ColumnType, ColumnValue, TableSchema};
pub use aa_tuple::{TupleHeader_DATA, TupleHeader_FLAGS, TupleRef};
pub use data_line::DataLine;
pub use data_line_physical_table::{PhysicalTable, PhysicalTableLayout, PhysicalTableSegmentSet};
pub use db7_segment_cache_mirror::SegmentCacheMirror;
pub use segment::{Segment, SegmentHeader_DATA, SegmentIndex, SegmentState};
