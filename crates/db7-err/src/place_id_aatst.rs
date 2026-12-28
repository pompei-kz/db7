//! Проверки формата идентификатора места в коде.

use super::PlaceId;

/// Проверяет создание идентификаторов без кавычек, включая идентификатор из цифр.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn p__creates_ids_without_quotes() {
  //
  //
  let letters: PlaceId = crate::p!(W8rQ4mN7xK);
  let digits: PlaceId = crate::p!(4928501736);
  //
  //

  assert_eq!(letters.to_string(), "W8rQ4mN7xK");
  assert_eq!(digits.to_string(), "4928501736");
}

/// Проверяет вывод идентификатора и отказ при неверной длине или символах.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
fn new__validates_format() {
  let valid: &str = "Ab123456Zx";
  let short: &str = "short";
  let non_ascii: &str = "Аб12345678";

  //
  //
  let id: PlaceId = PlaceId::new(valid);
  let short_result: std::thread::Result<PlaceId> = std::panic::catch_unwind(|| PlaceId::new(short));
  let non_ascii_result: std::thread::Result<PlaceId> = std::panic::catch_unwind(|| PlaceId::new(non_ascii));
  //
  //

  assert_eq!(id.to_string(), valid);
  assert!(short_result.is_err());
  assert!(non_ascii_result.is_err());
}
