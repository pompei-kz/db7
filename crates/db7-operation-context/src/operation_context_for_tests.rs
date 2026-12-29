//! Подготовка схемы и кортежей для тестов операционной.
//!
//! Определяет две колонки INT(4S) и передаёт значения общему кодировщику хранилища.

use std::io;

use db7_common::ByteOrder;
use db7_storage::{ColumnType, ColumnValue, TableSchema};

pub(super) fn two_int_columns() -> TableSchema<'static> {
  //
  TableSchema::new(&[ColumnType::Int32, ColumnType::Int32])
}

pub(super) fn int_pair(first: i32, second: i32) -> io::Result<Vec<u8>> {
  //
  two_int_columns().encode_tuple_body(ByteOrder::NATIVE, &[ColumnValue::Int32(first), ColumnValue::Int32(second)])
}
