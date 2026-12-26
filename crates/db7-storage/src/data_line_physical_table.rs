//! Раскладка линии данных физической таблицы.
//!
//! Задаёт отдельные наборы сегментных файлов для основных данных и аппендикса и предоставляет операции с ними.

use std::{
  io,
  path::{Path, PathBuf},
  sync::Arc,
};

use crate::{DataLine, DataLineLayout, LineOptions, Segment, SegmentCacheMirror, SegmentIndex};

/// Набор сегментных файлов физической таблицы. Каждый набор имеет собственную нумерацию сегментов.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub enum PhysicalTableSegmentSet {

  /// Основные сегменты таблицы в файлах `<id>.N`.
  Data,

  /// Сегменты с вынесенными значениями в файлах `<id>.appendix.N`.
  Appendix,
}

/// Раскладка линии физической таблицы. Задаёт код типа, заголовок сегмента и имена файлов обоих наборов.
#[derive(Clone, Copy, Debug)]
pub struct PhysicalTableLayout;

impl DataLineLayout for PhysicalTableLayout {
  type SegmentSet = PhysicalTableSegmentSet;

  const STRUCT_TYPE: u16 = 1;
  const SEGMENT_HEADER_SIZE_BYTES: u16 = 12;
  const SEGMENT_SETS: &'static [PhysicalTableSegmentSet] = &[PhysicalTableSegmentSet::Data, PhysicalTableSegmentSet::Appendix];

  fn file_prefix(id: u32, set: Self::SegmentSet) -> String {
    match set {
      PhysicalTableSegmentSet::Data => format!("{id}."),
      PhysicalTableSegmentSet::Appendix => format!("{id}.appendix."),
    }
  }
}

/// Хранилище сегментов данных и аппендикса физической таблицы.
pub struct PhysicalTable {
  /// Открытая линия физической таблицы с наборами сегментов данных и аппендикса.
  line: DataLine<PhysicalTableLayout>,
}

impl PhysicalTable {
  /// Создаёт линию физической таблицы с наборами `DATA` и `APPENDIX` в существующем каталоге.
  /// Параметры и возможные ошибки описаны в [`DataLine::create`].
  pub async fn create(directory: impl AsRef<Path>, id: u32, options: LineOptions, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    Ok(Self {
      line: DataLine::create(directory, id, options, cache).await?,
    })
  }

  /// Открывает существующую физическую таблицу монопольно, проверяет её тип и списки свободных сегментов.
  /// Условия и ошибки описаны в [`DataLine::open`].
  pub async fn open(directory: impl AsRef<Path>, id: u32, cache: Arc<SegmentCacheMirror>) -> io::Result<Self> {
    Ok(Self {
      line: DataLine::open(directory, id, cache).await?,
    })
  }

  /// Возвращает ссылку на открытую линию таблицы.
  pub fn line(&self) -> &DataLine<PhysicalTableLayout> {
    &self.line
  }

  /// Возвращает путь к файлу описания колонок `<id>.struct` этой таблицы.
  pub fn structure_path(&self) -> PathBuf {
    self.line.structure_path()
  }

  /// Выделяет пустой сегмент в выбранном наборе таблицы и возвращает его индекс.
  /// Сначала используются свободные сегменты этого набора. См. [`DataLine::allocate_segment`].
  pub async fn allocate_segment(&mut self, set: PhysicalTableSegmentSet) -> io::Result<SegmentIndex> {
    self.line.allocate_segment(set).await
  }

  /// Читает выделенный сегмент выбранного набора через кеш и вызывает `read` с представлением сегмента.
  /// Ошибки описаны в [`DataLine::read_segment`].
  pub async fn read_segment<T>(
    &self,
    set: PhysicalTableSegmentSet,
    index: SegmentIndex,
    read: impl FnOnce(Segment<'_>) -> T,
  ) -> io::Result<T> {
    self.line.read_segment(set, index, read).await
  }

  /// Заменяет содержимое выделенного сегмента готовыми байтами кортежей.
  /// Ограничения и ошибки описаны в [`DataLine::write_tuples`].
  pub async fn write_tuples(&mut self, set: PhysicalTableSegmentSet, index: SegmentIndex, tuples: &[&[u8]]) -> io::Result<()> {
    self.line.write_tuples(set, index, tuples).await
  }

  /// Возвращает пустой сегмент в список свободных сегментов выбранного набора.
  /// Перед вызовом нужно удалить все действующие ссылки на сегмент. См. [`DataLine::release_segment`].
  pub async fn release_segment(&mut self, set: PhysicalTableSegmentSet, index: SegmentIndex) -> io::Result<()> {
    self.line.release_segment(set, index).await
  }

  /// Сохраняет изменённые сегменты обоих наборов таблицы.
  /// Если запись завершилась ошибкой, возвращает её вызывающей стороне.
  pub async fn flush(&mut self) -> io::Result<()> {
    self.line.flush().await
  }
}
