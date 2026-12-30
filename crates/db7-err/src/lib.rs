//! Типы ошибок DB7 и преобразования ошибок ввода-вывода.

mod database_open_error;
mod db_error;
mod err_app;
mod err_common;
mod err_database;
mod err_file;
mod err_fs;
mod err_operation_context;
mod err_segment_cache_mirror;
mod err_server;
mod err_storage;
mod err_tr;
mod err_tui;
mod err_tuple;
mod err_wal;
mod error_code;
#[macro_use]
mod place_id;
mod err_io;

pub use database_open_error::DatabaseOpenError;
pub use db_error::{DbError, ErrorParameter, find_db_error};
pub use err_app::*;
pub use err_common::{err_invalid_data, err_invalid_input};
pub use err_database::err_invalid_database_metadata;
pub use err_database::*;
pub use err_file::err_file_io;
pub use err_fs::*;
pub use err_io::{err_new, err_other, err_reclassify, err_with_operation, err_with_path, err_with_place, with_parameter, with_parameters};
pub use err_operation_context::*;
pub use err_segment_cache_mirror::*;
pub use err_server::*;
pub use err_storage::*;
pub use err_tr::*;
pub use err_tui::*;
pub use err_tuple::{err_incomplete_tuple_header, err_invalid_tuple_header, err_tuple_header_reserved_flags};
pub use err_wal::*;
pub use err_wal::{err_wal_metadata_sync, err_wal_metadata_write};
pub use error_code::ErrorCode;
pub use place_id::PlaceId;
