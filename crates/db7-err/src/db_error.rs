//! Ошибка DB7 со стабильным кодом, параметрами и местом возникновения.

use std::{error::Error, fmt, io, path::PathBuf};

use crate::{ErrorCode, PlaceId};

/// Именованный параметр ошибки, доступный вызывающей стороне.
#[derive(Clone, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub enum ErrorParameter {

  /// Путь в файловой системе, сохранённый без преобразования в UTF-8.
  Path { name: &'static str, value: PathBuf },

  /// Числовое значение, например идентификатор или размер.
  Unsigned { name: &'static str, value: u64 },

  /// Текстовое значение, например имя параметра или операции.
  Text { name: &'static str, value: String },

  /// Логическое значение состояния или подтверждения.
  Boolean { name: &'static str, value: bool },
}

impl ErrorParameter {
  fn name(&self) -> &'static str {
    match self {
      Self::Path { name, .. } | Self::Unsigned { name, .. } | Self::Text { name, .. } | Self::Boolean { name, .. } => name,
    }
  }
}

/// Ошибка проекта с категорией, её кодом и контекстом.
#[derive(Debug)]
#[rustfmt::skip]
pub struct DbError {

  code: ErrorCode,

  place_id: PlaceId,

  message: String,

  parameters: Vec<ErrorParameter>,

  source: Option<Box<dyn Error + Send + Sync>>,
}

impl DbError {
  /// Создаёт ошибку заданной категории с контекстными параметрами.
  pub fn new(code: ErrorCode, place_id: PlaceId, message: &'static str, parameters: Vec<ErrorParameter>) -> Self {
    Self { code, place_id, message: message.into(), parameters, source: None }
  }

  /// Создаёт ошибку с исходной причиной, сохраняемой при распространении.
  pub fn with_source(code: ErrorCode, place_id: PlaceId, source: Box<dyn Error + Send + Sync>) -> Self {
    Self { code, place_id, message: source.to_string(), parameters: Vec::new(), source: Some(source) }
  }

  /// Добавляет категорию и пояснение к причине, сохраняя её место и параметры при наличии.
  pub(crate) fn with_context(code: ErrorCode, place_id: PlaceId, message: &'static str, source: io::Error) -> Self {
    let (place_id, parameters): (PlaceId, Vec<ErrorParameter>) = match find_db_error(&source) {
      Some(detail) => (detail.place_id(),
                       detail.parameters()
                             .to_vec()),
      None => (place_id, Vec::new()),
    };
    Self { code, place_id, message: message.into(), parameters, source: Some(Box::new(source)) }
  }

  /// Возвращает категорию и её стабильный числовой код.
  pub fn code(&self) -> ErrorCode {
    self.code
  }

  /// Возвращает место возникновения ошибки.
  pub fn place_id(&self) -> PlaceId {
    self.place_id
  }

  /// Возвращает параметры, связанные с ошибкой.
  pub fn parameters(&self) -> &[ErrorParameter] {
    &self.parameters
  }

  pub(crate) fn add_parameter(&mut self, parameter: ErrorParameter) {
    if !self.parameters
            .iter()
            .any(|existing: &ErrorParameter| existing.name() == parameter.name())
    {
      self.parameters
          .push(parameter);
    }
  }

  /// Оборачивает ошибку в `io::Error`, сохраняя требуемый вид для существующих интерфейсов.
  pub fn into_io(self, kind: io::ErrorKind) -> io::Error {
    io::Error::new(kind, self)
  }
}

impl fmt::Display for DbError {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(formatter,
           "{} :: [{}] {}",
           self.place_id,
           self.code
               .number(),
           self.message)?;
    for parameter in &self.parameters {
      match parameter {
        ErrorParameter::Path { name, value } => write!(formatter, "; {name}: {}", value.display())?,
        ErrorParameter::Unsigned { name, value } => write!(formatter, "; {name}: {value}")?,
        ErrorParameter::Text { name, value } => write!(formatter, "; {name}: {value}")?,
        ErrorParameter::Boolean { name, value } => write!(formatter, "; {name}: {value}")?,
      }
    }
    Ok(())
  }
}

impl Error for DbError {
  fn source(&self) -> Option<&(dyn Error + 'static)> {
    self.source
        .as_deref()
        .map(|error: &(dyn Error + Send + Sync + 'static)| error as &(dyn Error + 'static))
  }
}

/// Ищет структурированную ошибку DB7 в цепочке причин.
pub fn find_db_error<'a>(error: &'a (dyn Error + 'static)) -> Option<&'a DbError> {
  let mut current: Option<&(dyn Error + 'static)> = Some(error);
  while let Some(cause) = current {
    if let Some(found) = cause.downcast_ref::<DbError>() {
      return Some(found);
    }
    if let Some(error) = cause.downcast_ref::<io::Error>()
       && let Some(inner) = error.get_ref()
    {
      current = Some(inner);
      continue;
    }
    current = cause.source();
  }
  None
}
