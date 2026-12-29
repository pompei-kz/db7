//! Постоянный идентификатор конкретного места в исходном коде.

use std::fmt;

/// Десять латинских букв или цифр, закреплённых за одним местом в коде.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[rustfmt::skip]
pub struct PlaceId(

  &'static str,
);

impl PlaceId {
  /// Проверяет и сохраняет идентификатор, заранее сгенерированный для места в коде.
  /// Для идентификаторов в коде используйте макрос [`crate::p`], чтобы тест workspace проверял их уникальность.
  pub const fn new(value: &'static str) -> Self {
    //
    let bytes: &[u8] = value.as_bytes();
    assert!(bytes.len() == 10, "PlaceId must contain exactly 10 characters");
    let mut index: usize = 0;
    while index < bytes.len() {
      let byte: u8 = bytes[index];
      assert!(byte.is_ascii_alphanumeric(), "PlaceId must contain only ASCII letters and digits");
      index += 1;
    }
    Self(value)
  }
}

/// Создаёт постоянный идентификатор места из десяти латинских букв и цифр.
///
/// Идентификатор записывается без кавычек и проверяется при компиляции.
#[macro_export]
#[rustfmt::skip]
macro_rules! p {
  ($id:tt) => {{
    const PLACE_ID: $crate::PlaceId = $crate::PlaceId::new(stringify!($id));
    PLACE_ID
  }};
}

impl fmt::Display for PlaceId {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    //
    formatter.write_str(self.0)
  }
}

#[cfg(test)]
#[path = "place_id_aatst.rs"]
mod tests;
