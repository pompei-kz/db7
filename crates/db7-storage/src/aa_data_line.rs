//! Общие типы и интерфейс раскладки линий данных.
//!
//! Определяет метаданные, параметры создания и контракт именования сегментных файлов для разных типов линий.

use db7_common::ByteOrder;

/// 32-битный идентификатор линии данных. Ноль является допустимым идентификатором.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
#[rustfmt::skip]
pub struct DataLineId(

  u32,
);

impl DataLineId {
  /// Создаёт идентификатор из его числового значения.
  pub const fn new(value: u32) -> Self {
    //
    Self(value)
  }

  /// Возвращает числовое значение идентификатора.
  pub const fn get(self) -> u32 {
    //
    self.0
  }
}

impl std::fmt::Display for DataLineId {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    //
    std::fmt::Display::fmt(&self.0, formatter)
  }
}

/// Общие поля метаданных линии, занимающие первые 13 байт файла.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub struct DataLineMeta {

  /// Числовой код структуры хранения линии.
  pub struct_type: u16,

  /// Размер одного сегмента в байтах, одинаковый для всех наборов линии.
  pub segment_size_bytes: u32,

  /// Максимальное число сегментов в одном файле набора.
  pub segment_count_on_file: u32,

  /// Порядок байтов для пользовательских данных, формат которых использует это поле. `0` — little-endian, `1` — big-endian.
  pub data_byte_order: ByteOrder,

  /// Фиксированный размер заголовка сегмента в байтах для данного типа линии.
  pub segment_header_size_bytes: u16,
}

/// Размеры сегмента и файла, задаваемые при создании линии данных.
#[derive(Clone, Copy, Debug)]
#[rustfmt::skip]
pub struct LineOptions {

  /// Размер создаваемого сегмента в байтах. Допустимы степени двойки от 1 КиБ до 1 МиБ включительно.
  pub segment_size_bytes: u32,

  /// Положительное максимальное число сегментов в одном файле набора.
  pub segment_count_on_file: u32,
}

impl Default for LineOptions {
  /// Задаёт сегменты по 8 КиБ и до 131 072 сегментов на файл (1 ГиБ).
  fn default() -> Self {
    //
    Self { segment_size_bytes: 8192, segment_count_on_file: 131_072 }
  }
}

/// Раскладка сегментных файлов и голов списков для конкретного типа линии.
#[rustfmt::skip]
pub trait DataLineLayout: Send + Sync + 'static {

  /// Тип идентификатора набора сегментных файлов.
  type SegmentSet: Copy + Eq + Send + Sync + 'static;

  /// Код структуры хранения в метаданных линии.
  const STRUCT_TYPE: u16;

  /// Фиксированный размер заголовка сегмента в байтах.
  const SEGMENT_HEADER_SIZE_BYTES: u16;

  /// Каждый набор занимает одно восьмибайтовое поле головы в указанном порядке.
  const SEGMENT_SETS: &'static [Self::SegmentSet];

  /// Возвращает префикс имени файла линии `id` для набора `set`, включая точку перед номером файла.
  fn file_prefix(id: DataLineId, set: Self::SegmentSet) -> String;
}
