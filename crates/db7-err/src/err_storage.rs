//! Ошибки компонентов storage с параметрами.

use std::io;

use crate::{ErrorCode, ErrorParameter, PlaceId, err_invalid_data, err_invalid_input, err_new, err_other, with_parameters};

/// Формирует ошибку `UnexpectedBytesAfterTupleFields` с контекстными параметрами.
pub fn err_unexpected_bytes_after_tuple_fields(place_id: PlaceId, consumed_size: u64, data_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::UnexpectedBytesAfterTupleFields, "unexpected bytes after tuple fields"),
    [
      ErrorParameter::Unsigned { name: "consumed_size", value: consumed_size },
      ErrorParameter::Unsigned { name: "data_size", value: data_size },
    ],
  )
}

/// Формирует ошибку `InvalidTupleFieldLength` с контекстными параметрами.
pub fn err_invalid_tuple_field_length(place_id: PlaceId, column_index: u64, field_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidTupleFieldLength, "invalid tuple field length"),
    [
      ErrorParameter::Unsigned { name: "column_index", value: column_index },
      ErrorParameter::Unsigned { name: "field_size", value: field_size },
    ],
  )
}

/// Формирует ошибку `InvalidTupleFieldOffsets` с контекстными параметрами.
pub fn err_invalid_tuple_field_offsets(place_id: PlaceId, column_index: u64, start: u64, end: u64, data_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidTupleFieldOffsets, "invalid tuple field offsets"),
    [
      ErrorParameter::Unsigned { name: "column_index", value: column_index },
      ErrorParameter::Unsigned { name: "start", value: start },
      ErrorParameter::Unsigned { name: "end", value: end },
      ErrorParameter::Unsigned { name: "data_size", value: data_size },
    ],
  )
}

/// Формирует ошибку `TupleValueCountDiffersFromSchema` с контекстными параметрами.
pub fn err_tuple_value_count_differs_from_schema(place_id: PlaceId, expected_columns: u64, actual_values: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::TupleValueCountDiffersFromSchema, io::ErrorKind::InvalidInput, "tuple value count differs from schema"),
    [
      ErrorParameter::Unsigned { name: "expected_columns", value: expected_columns },
      ErrorParameter::Unsigned { name: "actual_values", value: actual_values },
    ],
  )
}

/// Формирует ошибку `InvalidSchemaDescriptorSizeOrCount` с контекстными параметрами.
pub fn err_invalid_schema_size(
  place_id: PlaceId,
  entry_size: u64,
  expected_entry_size: u64,
  column_count: u64,
  entries_size: u64,
) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidSchemaDescriptorSizeOrCount, "invalid schema descriptor size or count"),
    [
      ErrorParameter::Unsigned { name: "entry_size", value: entry_size },
      ErrorParameter::Unsigned { name: "expected_entry_size", value: expected_entry_size },
      ErrorParameter::Unsigned { name: "column_count", value: column_count },
      ErrorParameter::Unsigned { name: "entries_size", value: entries_size },
    ],
  )
}

/// Формирует ошибку `IncompleteTupleOffsets` с контекстными параметрами.
pub fn err_incomplete_tuple_offsets(place_id: PlaceId, expected_size: u64, actual_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::IncompleteTupleOffsets, "incomplete tuple offsets"),
    [
      ErrorParameter::Unsigned { name: "expected_size", value: expected_size },
      ErrorParameter::Unsigned { name: "actual_size", value: actual_size },
    ],
  )
}

/// Формирует ошибку `IncompleteTupleNullBitmap` с контекстными параметрами.
pub fn err_incomplete_tuple_null_bitmap(place_id: PlaceId, expected_size: u64, actual_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::IncompleteTupleNullBitmap, "incomplete tuple null bitmap"),
    [
      ErrorParameter::Unsigned { name: "expected_size", value: expected_size },
      ErrorParameter::Unsigned { name: "actual_size", value: actual_size },
    ],
  )
}

/// Формирует ошибку `InvalidTupleFlags` с контекстными параметрами.
pub fn err_invalid_tuple_flags(place_id: PlaceId, flags: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidTupleFlags, "invalid tuple flags"),
    [ErrorParameter::Unsigned { name: "flags", value: flags }],
  )
}

/// Формирует ошибку `MissingTupleFlags` с контекстными параметрами.
pub fn err_missing_tuple_flags(place_id: PlaceId, actual_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::MissingTupleFlags, "missing tuple flags"),
    [ErrorParameter::Unsigned { name: "actual_size", value: actual_size }],
  )
}

/// Формирует ошибку `UnsupportedColumnDescriptor` с контекстными параметрами.
pub fn err_unsupported_column_descriptor(place_id: PlaceId, type_code: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::UnsupportedColumnDescriptor, io::ErrorKind::Unsupported, "unsupported column descriptor"),
    [ErrorParameter::Unsigned { name: "type_code", value: type_code }],
  )
}

/// Формирует ошибку `IncompleteSchemaHeader` с контекстными параметрами.
pub fn err_incomplete_schema_header(place_id: PlaceId, actual_size: u64, required_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::IncompleteSchemaHeader, "incomplete schema header"),
    [
      ErrorParameter::Unsigned { name: "actual_size", value: actual_size },
      ErrorParameter::Unsigned { name: "required_size", value: required_size },
    ],
  )
}

/// Формирует ошибку `TuplesExceedSegment` с контекстными параметрами.
pub fn err_tuples_exceed_segment(place_id: PlaceId, required_size: u64, available_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::TuplesExceedSegment, "tuples exceed segment"),
    [
      ErrorParameter::Unsigned { name: "required_size", value: required_size },
      ErrorParameter::Unsigned { name: "available_size", value: available_size },
    ],
  )
}

/// Формирует ошибку `TuplesExceedSegment` с контекстными параметрами.
pub fn err_tuples_exceed_segment_2(place_id: PlaceId, used_size: u64, tuple_index: u64, tuple_size: u64, available_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::TuplesExceedSegment, "tuples exceed segment"),
    [
      ErrorParameter::Unsigned { name: "used_size", value: used_size },
      ErrorParameter::Unsigned { name: "tuple_index", value: tuple_index },
      ErrorParameter::Unsigned { name: "tuple_size", value: tuple_size },
      ErrorParameter::Unsigned { name: "available_size", value: available_size },
    ],
  )
}

/// Формирует ошибку `ATupleMustContainAtLeastOneByte` с контекстными параметрами.
pub fn err_a_tuple_must_contain_at_least_one_byte(place_id: PlaceId, tuple_index: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::ATupleMustContainAtLeastOneByte, "a tuple must contain at least one byte"),
    [ErrorParameter::Unsigned { name: "tuple_index", value: tuple_index }],
  )
}

/// Формирует ошибку `TooManyTuples` с контекстными параметрами.
pub fn err_too_many_tuples(place_id: PlaceId, tuple_count: u64, reference_width: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::TooManyTuples, "too many tuples"),
    [
      ErrorParameter::Unsigned { name: "tuple_count", value: tuple_count },
      ErrorParameter::Unsigned { name: "reference_width", value: reference_width },
    ],
  )
}

/// Формирует ошибку `InvalidTupleOffset` с контекстными параметрами.
pub fn err_invalid_tuple_offset(place_id: PlaceId, tuple_index: u64, offset: u64, previous_offset: u64, data_capacity: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidTupleOffset, "invalid tuple offset"),
    [
      ErrorParameter::Unsigned { name: "tuple_index", value: tuple_index },
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "previous_offset", value: previous_offset },
      ErrorParameter::Unsigned { name: "data_capacity", value: data_capacity },
    ],
  )
}

/// Формирует ошибку `TupleReferencesExceedSegment` с контекстными параметрами.
pub fn err_tuple_references_exceed_segment(place_id: PlaceId, segment_size: u64, header_size: u64, tuple_count: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::TupleReferencesExceedSegment, "tuple references exceed segment"),
    [
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
      ErrorParameter::Unsigned { name: "header_size", value: header_size },
      ErrorParameter::Unsigned { name: "tuple_count", value: tuple_count },
    ],
  )
}

/// Формирует ошибку `SegmentIsFree` с контекстными параметрами.
pub fn err_segment_is_free(place_id: PlaceId, next_free_segment: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::SegmentIsFree, "segment is free"),
    [ErrorParameter::Unsigned { name: "next_free_segment", value: next_free_segment }],
  )
}

/// Формирует ошибку `ShortSegment` с контекстными параметрами.
pub fn err_short_segment(place_id: PlaceId, actual_size: u64, required_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::ShortSegment, "short segment"),
    [
      ErrorParameter::Unsigned { name: "actual_size", value: actual_size },
      ErrorParameter::Unsigned { name: "required_size", value: required_size },
    ],
  )
}

/// Формирует ошибку `InvalidSegmentHeaderReserve` с контекстными параметрами.
pub fn err_invalid_segment_header_reserve(place_id: PlaceId, offset: u64, value: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidSegmentHeaderReserve, "invalid segment header reserve"),
    [
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "value", value },
    ],
  )
}

/// Формирует ошибку `InvalidSegmentState` с контекстными параметрами.
pub fn err_invalid_segment_state(place_id: PlaceId, state: u64, tuple_count: u64, next_segment: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidSegmentState, "invalid segment state"),
    [
      ErrorParameter::Unsigned { name: "state", value: state },
      ErrorParameter::Unsigned { name: "tuple_count", value: tuple_count },
      ErrorParameter::Unsigned { name: "next_segment", value: next_segment },
    ],
  )
}

/// Формирует ошибку `ShortSegmentHeader` с контекстными параметрами.
pub fn err_short_segment_header(place_id: PlaceId, actual_size: u64, minimum_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::ShortSegmentHeader, "short segment header"),
    [
      ErrorParameter::Unsigned { name: "actual_size", value: actual_size },
      ErrorParameter::Unsigned { name: "minimum_size", value: minimum_size },
    ],
  )
}

/// Формирует ошибку `SegmentCountOverflow` с контекстными параметрами.
pub fn err_segment_count_overflow(place_id: PlaceId, segment_count: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::SegmentCountOverflow, "segment count overflow"),
    [ErrorParameter::Unsigned { name: "segment_count", value: segment_count }],
  )
}

/// Формирует ошибку `InvalidSegmentFileLength` с контекстными параметрами.
pub fn err_invalid_segment_file_length(
  place_id: PlaceId,
  path: std::path::PathBuf,
  file_size: u64,
  segment_size: u64,
  segments_per_file: u64,
) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidSegmentFileLength, "invalid segment file length"),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Unsigned { name: "file_size", value: file_size },
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
      ErrorParameter::Unsigned { name: "segments_per_file", value: segments_per_file },
    ],
  )
}

/// Формирует ошибку `GapInSegmentFileNumbering` с контекстными параметрами.
pub fn err_gap_in_segment_file_numbering(
  place_id: PlaceId,
  directory: std::path::PathBuf,
  prefix: String,
  expected_index: u64,
  actual_index: u64,
) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::GapInSegmentFileNumbering, "gap in segment file numbering"),
    [
      ErrorParameter::Path { name: "directory", value: directory },
      ErrorParameter::Text { name: "prefix", value: prefix },
      ErrorParameter::Unsigned { name: "expected_index", value: expected_index },
      ErrorParameter::Unsigned { name: "actual_index", value: actual_index },
    ],
  )
}

/// Формирует ошибку `SegmentFileIndexIsNotCanonical` с контекстными параметрами.
pub fn err_segment_file_index_is_not_canonical(place_id: PlaceId, path: std::path::PathBuf) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::SegmentFileIndexIsNotCanonical, "segment file index is not canonical"),
    [ErrorParameter::Path { name: "path", value: path }],
  )
}

/// Формирует ошибку `TableHasNoRowVersionHeaders` с контекстными параметрами.
pub fn err_table_has_no_row_version_headers_2(place_id: PlaceId, table_id: u64) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::TableHasNoRowVersionHeaders, io::ErrorKind::InvalidInput, "table has no row version headers"),
    [ErrorParameter::Unsigned { name: "table_id", value: table_id }],
  )
}

/// Формирует ошибку `InvalidOrDuplicateSegmentFilePrefix` с контекстными параметрами.
pub fn err_invalid_or_duplicate_segment_file_prefix(place_id: PlaceId, data_line_id: u64, prefix: String) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::InvalidOrDuplicateSegmentFilePrefix, "invalid or duplicate segment file prefix"),
    [
      ErrorParameter::Unsigned { name: "data_line_id", value: data_line_id },
      ErrorParameter::Text { name: "prefix", value: prefix },
    ],
  )
}

/// Формирует ошибку `SegmentIndexOutOfRange` с контекстными параметрами.
pub fn err_segment_index_out_of_range(place_id: PlaceId, segment_index: u64, segment_count: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::SegmentIndexOutOfRange, "segment index out of range"),
    [
      ErrorParameter::Unsigned { name: "segment_index", value: segment_index },
      ErrorParameter::Unsigned { name: "segment_count", value: segment_count },
    ],
  )
}

/// Формирует ошибку `UnknownSegmentSet` с контекстными параметрами.
pub fn err_unknown_segment_set(place_id: PlaceId, data_line_id: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::UnknownSegmentSet, "unknown segment set"),
    [ErrorParameter::Unsigned { name: "data_line_id", value: data_line_id }],
  )
}

/// Формирует ошибку `DataLineRequiresRecoveryAfterAnInterruptedUpdate` с контекстными параметрами.
pub fn err_line_needs_recovery(place_id: PlaceId, data_line_id: u64, directory: std::path::PathBuf) -> io::Error {
  //
  with_parameters(
    err_other(
      place_id,
      ErrorCode::DataLineRequiresRecoveryAfterAnInterruptedUpdate,
      "data line requires recovery after an interrupted update",
    ),
    [
      ErrorParameter::Unsigned { name: "data_line_id", value: data_line_id },
      ErrorParameter::Path { name: "directory", value: directory },
    ],
  )
}

/// Формирует ошибку `OnlyAllocatedEmptySegmentCanBeReleased` с контекстными параметрами.
pub fn err_segment_not_empty(
  place_id: PlaceId,
  data_line_id: u64,
  segment_index: u64,
  tuple_count: u64,
  segment_state: String,
) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::OnlyAllocatedEmptySegmentCanBeReleased, "only an allocated empty segment can be released"),
    [
      ErrorParameter::Unsigned { name: "data_line_id", value: data_line_id },
      ErrorParameter::Unsigned { name: "segment_index", value: segment_index },
      ErrorParameter::Unsigned { name: "tuple_count", value: tuple_count },
      ErrorParameter::Text { name: "segment_state", value: segment_state },
    ],
  )
}

/// Формирует ошибку `FileLengthOverflow` с контекстными параметрами.
pub fn err_file_length_overflow(place_id: PlaceId, path: std::path::PathBuf, offset: u64, segment_size: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::FileLengthOverflow, "file length overflow"),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
    ],
  )
}

/// Формирует ошибку `UnexpectedSegmentFileLengthBeforeExtension` с контекстными параметрами.
pub fn err_unexpected_segment_file_length_before_extension(
  place_id: PlaceId,
  path: std::path::PathBuf,
  actual_size: u64,
  expected_size: u64,
) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::UnexpectedSegmentFileLengthBeforeExtension, "unexpected segment file length before extension"),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Unsigned { name: "actual_size", value: actual_size },
      ErrorParameter::Unsigned { name: "expected_size", value: expected_size },
    ],
  )
}

/// Формирует ошибку `SegmentIndexExhausted` с контекстными параметрами.
pub fn err_segment_index_exhausted(place_id: PlaceId, segment_index: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::SegmentIndexExhausted, "segment index exhausted"),
    [ErrorParameter::Unsigned { name: "segment_index", value: segment_index }],
  )
}

/// Формирует ошибку `FreeListPointsToAnAllocatedSegment` с контекстными параметрами.
pub fn err_allocated_free_segment(place_id: PlaceId, data_line_id: u64, segment_index: u64, prefix: String) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::FreeListPointsToAnAllocatedSegment, "free list points to an allocated segment"),
    [
      ErrorParameter::Unsigned { name: "data_line_id", value: data_line_id },
      ErrorParameter::Unsigned { name: "segment_index", value: segment_index },
      ErrorParameter::Text { name: "prefix", value: prefix },
    ],
  )
}

/// Формирует ошибку `InvalidDataLineMetadataLength` с контекстными параметрами.
pub fn err_invalid_data_line_metadata_length(
  place_id: PlaceId,
  path: std::path::PathBuf,
  actual_size: u64,
  expected_size: u64,
) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidDataLineMetadataLength, "invalid data line metadata length"),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Unsigned { name: "actual_size", value: actual_size },
      ErrorParameter::Unsigned { name: "expected_size", value: expected_size },
    ],
  )
}

/// Формирует ошибку `SegmentFilesAlreadyExist` с контекстными параметрами.
pub fn err_segment_files_already_exist(place_id: PlaceId, directory: std::path::PathBuf, data_line_id: u64, prefix: String) -> io::Error {
  //
  with_parameters(
    err_new(place_id, ErrorCode::SegmentFilesAlreadyExist, io::ErrorKind::AlreadyExists, "segment files already exist"),
    [
      ErrorParameter::Path { name: "directory", value: directory },
      ErrorParameter::Unsigned { name: "data_line_id", value: data_line_id },
      ErrorParameter::Text { name: "prefix", value: prefix },
    ],
  )
}

/// Формирует ошибку `SegmentExceedsCacheCapacity` с контекстными параметрами.
pub fn err_segment_exceeds_cache_capacity_2(place_id: PlaceId, segment_size: u64, cache_limit: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_input(place_id, ErrorCode::SegmentExceedsCacheCapacity, "segment exceeds cache capacity"),
    [
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
      ErrorParameter::Unsigned { name: "cache_limit", value: cache_limit },
    ],
  )
}

/// Формирует ошибку `InvalidDataLineMetadata` с контекстными параметрами.
pub fn err_invalid_line_meta(
  place_id: PlaceId,
  struct_type: u64,
  segment_size: u64,
  header_size: u64,
  segments_per_file: u64,
) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidDataLineMetadata, "invalid data line metadata"),
    [
      ErrorParameter::Unsigned { name: "struct_type", value: struct_type },
      ErrorParameter::Unsigned { name: "segment_size", value: segment_size },
      ErrorParameter::Unsigned { name: "header_size", value: header_size },
      ErrorParameter::Unsigned { name: "segments_per_file", value: segments_per_file },
    ],
  )
}

/// Формирует ошибку `InvalidDataLineByteOrder` с контекстными параметрами.
pub fn err_invalid_data_line_byte_order(place_id: PlaceId, byte_order: u64) -> io::Error {
  //
  with_parameters(
    err_invalid_data(place_id, ErrorCode::InvalidDataLineByteOrder, "invalid data line byte order"),
    [ErrorParameter::Unsigned { name: "byte_order", value: byte_order }],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_too_many_table_columns(place_id: crate::PlaceId, source: io::Error, column_count: u64) -> io::Error {
  //
  crate::with_parameters(
    crate::err_reclassify(place_id, ErrorCode::TooManyTableColumns, io::ErrorKind::InvalidInput, "too many table columns", source),
    [ErrorParameter::Unsigned { name: "column_count", value: column_count }],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_tuple_data_exceeds_u32(place_id: crate::PlaceId, source: io::Error, column_index: u64, data_size: u64) -> io::Error {
  //
  crate::with_parameters(
    crate::err_reclassify(place_id, ErrorCode::TupleDataExceedsU32, io::ErrorKind::InvalidInput, "tuple data exceeds u32", source),
    [
      ErrorParameter::Unsigned { name: "column_index", value: column_index },
      ErrorParameter::Unsigned { name: "data_size", value: data_size },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_free_list_offset(place_id: crate::PlaceId, source: io::Error, path: &std::path::Path, offset: u64) -> io::Error {
  //
  crate::with_parameters(crate::err_with_path(place_id, source, path), [ErrorParameter::Unsigned { name: "offset", value: offset }])
}

/// Формирует ошибку с параметрами операции.
pub fn err_free_list_offset_2(place_id: crate::PlaceId, source: io::Error, path: &std::path::Path, offset: u64) -> io::Error {
  //
  crate::with_parameters(crate::err_with_path(place_id, source, path), [ErrorParameter::Unsigned { name: "offset", value: offset }])
}

/// Формирует ошибку с параметрами операции.
pub fn err_invalid_segment_file_index(place_id: crate::PlaceId, source: io::Error, path: std::path::PathBuf) -> io::Error {
  //
  crate::with_parameters(
    crate::err_reclassify(place_id, ErrorCode::InvalidSegmentFileIndex, io::ErrorKind::InvalidData, "invalid segment file index", source),
    [ErrorParameter::Path { name: "path", value: path }],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_data_line_segment_set_index_offset_head(
  place_id: crate::PlaceId,
  source: io::Error,
  segment_set_index: u64,
  offset: u64,
  head: u64,
) -> io::Error {
  //
  crate::with_parameters(
    crate::err_with_place(place_id, source),
    [
      ErrorParameter::Unsigned { name: "segment_set_index", value: segment_set_index },
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "head", value: head },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_data_line_segment_set_index(place_id: crate::PlaceId, source: io::Error, segment_set_index: u64) -> io::Error {
  //
  crate::with_parameters(
    crate::err_with_place(place_id, source),
    [ErrorParameter::Unsigned { name: "segment_set_index", value: segment_set_index }],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_data_line_segment_set_index_offset(
  place_id: crate::PlaceId,
  source: io::Error,
  segment_set_index: u64,
  offset: u64,
) -> io::Error {
  //
  crate::with_parameters(
    crate::err_with_place(place_id, source),
    [
      ErrorParameter::Unsigned { name: "segment_set_index", value: segment_set_index },
      ErrorParameter::Unsigned { name: "offset", value: offset },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_data_line_length(place_id: crate::PlaceId, source: io::Error, path: &std::path::Path, length: u64) -> io::Error {
  //
  crate::with_parameters(crate::err_with_path(place_id, source, path), [ErrorParameter::Unsigned { name: "length", value: length }])
}

/// Формирует ошибку с параметрами операции.
pub fn err_data_line_offset_size(place_id: crate::PlaceId, source: io::Error, path: &std::path::Path, offset: u64, size: u64) -> io::Error {
  //
  crate::with_parameters(
    crate::err_with_path(place_id, source, path),
    [
      ErrorParameter::Unsigned { name: "offset", value: offset },
      ErrorParameter::Unsigned { name: "size", value: size },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_line_outside_database(
  place_id: crate::PlaceId,
  source: io::Error,
  path: std::path::PathBuf,
  database_root: std::path::PathBuf,
) -> io::Error {
  //
  crate::with_parameters(
    crate::err_reclassify(
      place_id,
      ErrorCode::DataLineDirectoryMustBeInsideTheDatabaseRoot,
      io::ErrorKind::InvalidInput,
      "data line directory must be inside the database root",
      source,
    ),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Path { name: "database_root", value: database_root },
    ],
  )
}

/// Формирует ошибку с параметрами операции.
pub fn err_line_outside_database_2(
  place_id: crate::PlaceId,
  source: io::Error,
  path: std::path::PathBuf,
  database_root: std::path::PathBuf,
) -> io::Error {
  //
  crate::with_parameters(
    crate::err_reclassify(
      place_id,
      ErrorCode::DataLineDirectoryMustBeInsideTheDatabaseRoot,
      io::ErrorKind::InvalidInput,
      "data line directory must be inside the database root",
      source,
    ),
    [
      ErrorParameter::Path { name: "path", value: path },
      ErrorParameter::Path { name: "database_root", value: database_root },
    ],
  )
}

/// Формирует ошибку некорректного маркера формата версий строк.
pub fn err_row_version_format_marker(
  place_id: PlaceId,
  path: std::path::PathBuf,
  expected_size: u64,
  actual_marker: String,
  actual_size: Option<u64>,
) -> io::Error {
  //
  let mut parameters: Vec<ErrorParameter> = vec![
    ErrorParameter::Path { name: "path", value: path },
    ErrorParameter::Unsigned { name: "expected_size", value: expected_size },
    ErrorParameter::Text { name: "actual_marker", value: actual_marker },
  ];
  if let Some(size) = actual_size {
    parameters.push(ErrorParameter::Unsigned { name: "actual_size", value: size });
  }
  with_parameters(err_invalid_data(place_id, ErrorCode::InvalidRowVersionFormatMarker, "invalid row version format marker"), parameters)
}

/// Формирует ошибку адреса версии строки с идентификатором таблицы и координатами кортежа.
fn err_row_version_address(place_id: PlaceId, code: ErrorCode, table_id: u64, segment_index: u64, tuple_index: u64) -> io::Error {
  //
  let message: &'static str = match code {
    ErrorCode::RowVersionSlotIsEmpty => "row version slot is empty",
    _ => "unknown row version",
  };
  with_parameters(
    err_invalid_data(place_id, code, message),
    [
      ErrorParameter::Unsigned { name: "table_id", value: table_id },
      ErrorParameter::Unsigned { name: "segment_index", value: segment_index },
      ErrorParameter::Unsigned { name: "tuple_index", value: tuple_index },
    ],
  )
}

/// Формирует ошибку пустого слота версии строки.
pub fn err_empty_row_slot(place_id: PlaceId, table_id: u64, segment_index: u64, tuple_index: u64) -> io::Error {
  //
  err_row_version_address(place_id, ErrorCode::RowVersionSlotIsEmpty, table_id, segment_index, tuple_index)
}

/// Формирует ошибку отсутствующего адреса версии строки.
pub fn err_unknown_row_address(place_id: PlaceId, table_id: u64, segment_index: u64, tuple_index: u64) -> io::Error {
  //
  err_row_version_address(place_id, ErrorCode::UnknownRowVersion, table_id, segment_index, tuple_index)
}
