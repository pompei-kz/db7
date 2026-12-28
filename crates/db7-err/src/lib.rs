//! Типы ошибок DB7 и преобразования ошибок ввода-вывода.

mod database_open_error;
mod place_id;

pub use database_open_error::DatabaseOpenError;
pub use place_id::PlaceId;
