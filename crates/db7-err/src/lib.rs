//! Типы ошибок DB7 и преобразования ошибок ввода-вывода.

mod database_open_error;
mod db_error;
mod error_code;
#[macro_use]
mod place_id;
mod io_error;

pub use database_open_error::DatabaseOpenError;
pub use db_error::{DbError, ErrorParameter, find_db_error};
pub use error_code::ErrorCode;
pub use io_error::{new, other, reclassify, with_operation, with_parameter, with_parameters, with_path, with_place};
pub use place_id::PlaceId;
