//! Проверки постоянных числовых значений категорий ошибок.

/// Проверяет, что все явно указанные коды перечислены последовательно начиная с единицы.
#[test]
fn error_codes_are_sequential() {
  let source: &str = include_str!("error_code.rs");
  let declaration: &str = source.split("pub enum ErrorCode {")
                                .nth(1)
                                .unwrap()
                                .split('}')
                                .next()
                                .unwrap();

  //
  //
  let codes: Vec<u32> = declaration.lines()
                                   .filter_map(|line: &str| {
                                     line.split_once(" = ")
                                         .map(|(_, value): (&str, &str)| {
                                           value.trim_end_matches(',')
                                                .parse::<u32>()
                                                .unwrap()
                                         })
                                   })
                                   .collect();
  //
  //

  assert!(!codes.is_empty());
  for (index, code) in codes.iter()
                            .enumerate()
  {
    assert_eq!(*code, index as u32 + 1);
  }
}

/// Проверяет, что ранее назначенные числовые коды не меняют категорию и порядок.
#[test]
fn existing_error_codes_remain_stable() {
  let source: &str = include_str!("error_code.rs");
  let declaration: &str = source.split("pub enum ErrorCode {")
                                .nth(1)
                                .unwrap()
                                .split('}')
                                .next()
                                .unwrap();
  let baseline: &str = include_str!("error_code_baseline.txt");

  //
  //
  let actual: Vec<String> = declaration.lines()
                                       .filter_map(|line: &str| {
                                         line.trim()
                                             .split_once(" = ")
                                             .map(|(name, value): (&str, &str)| format!("{name}={}", value.trim_end_matches(',')))
                                       })
                                       .collect();
  //
  //

  for (index, expected) in baseline.lines()
                                   .enumerate()
  {
    assert_eq!(actual.get(index)
                     .map(String::as_str),
               Some(expected));
  }
}
