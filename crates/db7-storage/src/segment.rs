//! Бинарная раскладка сегмента и доступ к его кортежам.
//!
//! Читает и записывает заголовки и использует компактные ссылки на кортежи, ширина которых зависит от размера сегмента.

use db7_err::{
  err_a_tuple_must_contain_at_least_one_byte, err_invalid_segment_header_reserve, err_invalid_segment_state, err_invalid_tuple_offset,
  err_segment_is_free, err_short_segment, err_short_segment_header, err_too_many_tuples, err_tuple_references_exceed_segment,
  err_tuples_exceed_segment, err_tuples_exceed_segment_2, p,
};

use std::{io, ops::Range};

/// Суммарная ширина полей состояния и ссылки в начале заголовка, в байтах.
pub(crate) const HEADER_FIELDS: usize = size_of::<SegmentHeaderPrefix_DATA>();
const _: () = assert!(HEADER_FIELDS == 9);
/// Дисковое значение, обозначающее отсутствие ссылки на сегмент.
pub(crate) const NO_SEGMENT: u64 = u64::MAX;

/// Индекс сегмента в пределах одного набора файлов.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[rustfmt::skip]
pub struct SegmentIndex(

  /// Номер сегмента внутри набора файлов, считая с нуля.
  pub u64,
);

/// Состояние выделения сегмента, записанное в его заголовке.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub enum SegmentState {

  /// Сегмент выделен. Он может содержать кортежи или быть пустым.
  Allocated,

  /// Сегмент свободен и входит в список для повторного выделения.
  Free {
    /// Следующий свободный сегмент в этом наборе. В конце списка — `None`.
    next_free_segment: Option<SegmentIndex>,
  },
}

/// Декодированные служебные поля сегмента.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
pub struct SegmentHeader_DATA {

  /// Состояние сегмента и, если он свободен, ссылка на следующий свободный сегмент.
  pub state: SegmentState,

  /// Количество кортежей в сегменте. Для свободного сегмента равно нулю.
  pub tuple_count: u32,
}

/// Декодирует дисковую ссылку `value`. Признак отсутствия ссылки преобразуется в `None`.
pub(crate) fn decode_index(value: u64) -> Option<SegmentIndex> {
  //
  (value != NO_SEGMENT).then_some(SegmentIndex(value))
}

/// Кодирует индекс сегмента `index`, используя [`NO_SEGMENT`] для `None`.
pub(crate) fn encode_index(index: Option<SegmentIndex>) -> u64 {
  //
  index.map_or(NO_SEGMENT, |index: SegmentIndex| index.0)
}

/// Определяет ширину ссылки на кортеж по размеру сегмента `size` в байтах.
/// Такая же ширина используется для числа кортежей.
pub(crate) fn index_width(size: usize) -> usize {
  //
  if size <= 65_536 { 2 } else { 3 }
}

/// Неизменная по длине часть заголовка сегмента.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct SegmentHeaderPrefix_DATA {

  /// Код состояния сегмента.
  state: u8,

  /// Ссылка на следующий свободный сегмент, в формате little-endian.
  next: u64,
}

/// Трёхбайтовое число little-endian, используемое в больших сегментах.
#[repr(transparent)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct U24Bytes_DATA(

  /// Младшие три байта.
  [u8; 3],
);

impl U24Bytes_DATA {
  fn new(value: usize) -> Self {
    //
    let word: u32 = u32::try_from(value).expect("segment offset fits in u32");
    assert!(word <= 0xff_ffff, "segment offset fits in u24");
    let [low, middle, high, _]: [u8; 4] = word.to_le_bytes();
    Self([low, middle, high])
  }

  fn get(self) -> usize {
    //
    let [low, middle, high]: [u8; 3] = self.0;
    let word: u32 = u32::from_le_bytes([low, middle, high, 0]);
    word as usize
  }
}

fn read_small(bytes: &[u8]) -> usize {
  //
  if bytes.len() == 2 {
    usize::from(u16::from_le(bytemuck::pod_read_unaligned(bytes)))
  } else {
    let value: U24Bytes_DATA = bytemuck::pod_read_unaligned(bytes);
    value.get()
  }
}

fn write_small(bytes: &mut [u8], value: usize) {
  //
  if bytes.len() == 2 {
    bytes.copy_from_slice(bytemuck::bytes_of(&u16::try_from(value).expect("segment offset fits in u16").to_le()));
  } else {
    bytes.copy_from_slice(bytemuck::bytes_of(&U24Bytes_DATA::new(value)));
  }
}

impl SegmentHeader_DATA {
  /// Читает заголовок из `bytes`. `width` — ширина поля числа кортежей в байтах.
  /// Возвращает ошибку при усечённом заголовке или недопустимом сочетании его полей.
  pub(crate) fn decode(bytes: &[u8], width: usize) -> io::Result<Self> {
    //
    if bytes.len() < HEADER_FIELDS + width {
      return Err(err_short_segment_header(p!(k4LeNO1w4s), bytes.len() as u64, (HEADER_FIELDS + width) as u64));
    }
    let prefix: SegmentHeaderPrefix_DATA = bytemuck::pod_read_unaligned(&bytes[..HEADER_FIELDS]);
    let next: Option<SegmentIndex> = decode_index(u64::from_le(prefix.next));
    let tuple_count: u32 = read_small(&bytes[bytes.len() - width..]) as u32;
    let state: SegmentState = match (prefix.state, next, tuple_count) {
      (0, None, _) => SegmentState::Allocated,
      (1, next, 0) => SegmentState::Free { next_free_segment: next },
      _ => {
        return Err(err_invalid_segment_state(p!(zTPdFJzHqx), prefix.state.into(), tuple_count.into(), u64::from_le(prefix.next)));
      }
    };
    if let Some((offset, value)) = bytes[HEADER_FIELDS..bytes.len() - width]
      .iter()
      .copied()
      .enumerate()
      .find(|(_, byte): &(usize, u8)| *byte != 0)
    {
      return Err(err_invalid_segment_header_reserve(p!(KECK1tivKg), (HEADER_FIELDS + offset) as u64, value.into()));
    }
    Ok(Self { state, tuple_count })
  }

  /// Записывает заголовок в `bytes`, обнуляя резерв. `width` — ширина поля числа кортежей в байтах.
  /// Вызывающая сторона передаёт буфер полного заголовка и число кортежей, помещающееся в поле.
  pub(crate) fn write(self, bytes: &mut [u8], width: usize) {
    //
    bytes.fill(0);
    let (state, next): (u8, Option<SegmentIndex>) = match self.state {
      SegmentState::Allocated => (0, None),
      SegmentState::Free { next_free_segment } => (1, next_free_segment),
    };
    let prefix: SegmentHeaderPrefix_DATA = SegmentHeaderPrefix_DATA { state, next: encode_index(next).to_le() };
    bytes[..HEADER_FIELDS].copy_from_slice(bytemuck::bytes_of(&prefix));
    let count_offset: usize = bytes.len() - width;
    write_small(&mut bytes[count_offset..], self.tuple_count as usize);
  }
}

/// Проверенное представление выделенного сегмента.
#[rustfmt::skip]
pub struct Segment<'a> {

  /// Полный буфер сегмента вместе с заголовком и массивом ссылок.
  bytes: &'a [u8],

  /// Размер заголовка в байтах и смещение начала массива ссылок.
  header_size: usize,

  /// Ширина одной ссылки на кортеж в байтах.
  width: usize,

  /// Проверенное количество кортежей, доступных по индексу.
  count: usize,
}

impl<'a> Segment<'a> {
  /// Проверяет заголовок и смещения кортежей в полном буфере сегмента `bytes`.
  /// `header_size` задаёт размер заголовка в байтах. Свободный сегмент или повреждённая раскладка дают ошибку.
  pub(crate) fn decode(bytes: &'a [u8], header_size: usize, allow_empty: bool) -> io::Result<Self> {
    //
    let width: usize = index_width(bytes.len());
    let header: SegmentHeader_DATA = SegmentHeader_DATA::decode(
      bytes
        .get(..header_size)
        .ok_or_else(|| err_short_segment(p!(Ft1ishGLn5), bytes.len() as u64, header_size as u64))?,
      width,
    )?;
    if let SegmentState::Free { next_free_segment } = header.state {
      return Err(err_segment_is_free(p!(BE4NE0gmZ9), encode_index(next_free_segment)));
    }
    let count: usize = header.tuple_count as usize;
    let first_data: usize = header_size + count * width;
    if first_data > bytes.len() {
      return Err(err_tuple_references_exceed_segment(p!(asWLuKuidl), bytes.len() as u64, header_size as u64, count as u64));
    }
    let segment: Self = Self { bytes, header_size, width, count };
    let mut previous: usize = 0;
    for i in 0..count {
      let offset: usize = segment.offset(i);
      if offset < previous || (!allow_empty && offset == previous) || offset > bytes.len() - first_data {
        return Err(err_invalid_tuple_offset(p!(ILmEbR3f1n), i as u64, offset as u64, previous as u64, (bytes.len() - first_data) as u64));
      }
      previous = offset;
    }
    Ok(segment)
  }

  /// Возвращает число слотов, включая пустые в версионных сегментах.
  pub fn tuple_count(&self) -> usize {
    //
    self.count
  }

  /// Возвращает байты кортежа по индексу, считая с нуля.
  /// Возвращает `None` для пустого слота и индекса вне массива ссылок.
  pub fn tuple(&self, index: usize) -> Option<&'a [u8]> {
    //
    self
      .tuple_range(index)
      .filter(|range: &Range<usize>| !range.is_empty())
      .map(|range: Range<usize>| &self.bytes[range])
  }

  /// Возвращает байты всего сегмента, включая заголовок и массив ссылок на кортежи.
  pub fn bytes(&self) -> &'a [u8] {
    //
    self.bytes
  }

  fn offset(&self, index: usize) -> usize {
    //
    let start: usize = self.header_size + index * self.width;
    read_small(&self.bytes[start..start + self.width])
  }

  fn tuple_range(&self, index: usize) -> Option<Range<usize>> {
    //
    if index >= self.count {
      return None;
    }
    let previous: usize = if index == 0 { 0 } else { self.offset(index - 1) };
    Some(self.bytes.len() - self.offset(index)..self.bytes.len() - previous)
  }
}

/// Проверяет, что кортежи и ссылки на них помещаются в сегмент.
/// Политика `allow_empty` разрешает оставлять пустые слоты.
/// `size` — полный размер сегмента, `header_size` — размер его заголовка. Оба заданы в байтах.
pub(crate) fn check_tuples(size: usize, header_size: usize, tuples: &[&[u8]], allow_empty: bool) -> io::Result<()> {
  //
  let width: usize = index_width(size);
  let available: usize = size - header_size;
  let overhead: usize = tuples
    .len()
    .checked_mul(width)
    .ok_or_else(|| err_too_many_tuples(p!(vzcSiYZ6GM), tuples.len() as u64, width as u64))?;
  let mut used: usize = overhead;
  for (index, tuple) in tuples.iter().enumerate() {
    if !allow_empty && tuple.is_empty() {
      return Err(err_a_tuple_must_contain_at_least_one_byte(p!(y9Gf8nCfNI), index as u64));
    }
    used = used
      .checked_add(tuple.len())
      .ok_or_else(|| err_tuples_exceed_segment_2(p!(wMV576NLpr), used as u64, index as u64, tuple.len() as u64, available as u64))?;
  }
  if used > available {
    return Err(err_tuples_exceed_segment(p!(cAPAvYAc7W), used as u64, available as u64));
  }
  Ok(())
}

/// Заменяет кортежи в полном буфере сегмента `bytes` и обновляет заголовок и массив ссылок.
/// `header_size` задаёт размер заголовка в байтах. `tuples` должны пройти [`check_tuples`] до записи.
pub(crate) fn write_tuples(bytes: &mut [u8], header_size: usize, tuples: &[&[u8]]) {
  //
  let width: usize = index_width(bytes.len());
  let size: usize = bytes.len();
  bytes[header_size..].fill(0);
  SegmentHeader_DATA { state: SegmentState::Allocated, tuple_count: tuples.len() as u32 }.write(&mut bytes[..header_size], width);
  let mut offset: usize = 0;
  for (i, tuple) in tuples.iter().enumerate() {
    let end: usize = size - offset;
    offset += tuple.len();
    bytes[size - offset..end].copy_from_slice(tuple);
    let slot: usize = header_size + i * width;
    write_small(&mut bytes[slot..slot + width], offset);
  }
}

#[cfg(test)]
#[path = "segment_aatst.rs"]
mod tests;
