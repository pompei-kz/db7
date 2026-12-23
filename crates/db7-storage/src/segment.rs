use std::{io, ops::Range};

pub(crate) const HEADER_FIELDS: usize = 9;
pub(crate) const NO_SEGMENT: u64 = u64::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SegmentIndex(
  /// Номер сегмента внутри набора файлов, считая с нуля.
  pub u64,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentState {
  Allocated,
  Free {
    /// Следующий свободный сегмент в этом наборе. В конце списка — `None`.
    next_free_segment: Option<SegmentIndex>,
  },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentHeader {
  /// Состояние сегмента и, если он свободен, ссылка на следующий свободный сегмент.
  pub state: SegmentState,
  /// Количество кортежей в сегменте. Для свободного сегмента равно нулю.
  pub tuple_count: u32,
}

pub(crate) fn invalid(message: &'static str) -> io::Error {
  io::Error::new(io::ErrorKind::InvalidData, message)
}

pub(crate) fn bad_input(message: &'static str) -> io::Error {
  io::Error::new(io::ErrorKind::InvalidInput, message)
}

pub(crate) fn decode_index(value: u64) -> Option<SegmentIndex> {
  (value != NO_SEGMENT).then_some(SegmentIndex(value))
}

pub(crate) fn encode_index(index: Option<SegmentIndex>) -> u64 {
  index.map_or(NO_SEGMENT, |index| index.0)
}

pub(crate) fn index_width(size: usize) -> usize {
  if size <= 65_536 { 2 } else { 3 }
}

fn read_small(bytes: &[u8]) -> usize {
  let mut word: [u8; 4] = [0; 4];
  word[..bytes.len()].copy_from_slice(bytes);
  u32::from_le_bytes(word) as usize
}

fn write_small(bytes: &mut [u8], value: usize) {
  bytes.copy_from_slice(&(value as u32).to_le_bytes()[..bytes.len()]);
}

impl SegmentHeader {
  pub(crate) fn decode(bytes: &[u8], width: usize) -> io::Result<Self> {
    if bytes.len() < HEADER_FIELDS + width {
      return Err(invalid("short segment header"));
    }
    let next: Option<SegmentIndex> =
      decode_index(u64::from_le_bytes(bytes[1..9].try_into().unwrap()));
    let tuple_count: u32 = read_small(&bytes[bytes.len() - width..]) as u32;
    let state: SegmentState = match (bytes[0], next, tuple_count) {
      (0, None, _) => SegmentState::Allocated,
      (1, next, 0) => SegmentState::Free {
        next_free_segment: next,
      },
      _ => return Err(invalid("invalid segment state")),
    };
    if bytes[9..bytes.len() - width].iter().any(|&byte| byte != 0) {
      return Err(invalid("invalid segment header reserve"));
    }
    Ok(Self { state, tuple_count })
  }

  pub(crate) fn write(self, bytes: &mut [u8], width: usize) {
    bytes.fill(0);
    let next: Option<SegmentIndex> = match self.state {
      SegmentState::Allocated => None,
      SegmentState::Free { next_free_segment } => {
        bytes[0] = 1;
        next_free_segment
      }
    };
    bytes[1..9].copy_from_slice(&encode_index(next).to_le_bytes());
    let count_offset: usize = bytes.len() - width;
    write_small(&mut bytes[count_offset..], self.tuple_count as usize);
  }
}

/// Проверенное представление выделенного сегмента.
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
  pub(crate) fn decode(bytes: &'a [u8], header_size: usize) -> io::Result<Self> {
    let width: usize = index_width(bytes.len());
    let header: SegmentHeader = SegmentHeader::decode(
      bytes
        .get(..header_size)
        .ok_or_else(|| invalid("short segment"))?,
      width,
    )?;
    if header.state != SegmentState::Allocated {
      return Err(bad_input("segment is free"));
    }
    let count: usize = header.tuple_count as usize;
    let first_data: usize = header_size + count * width;
    if first_data > bytes.len() {
      return Err(invalid("tuple references exceed segment"));
    }
    let segment: Self = Self {
      bytes,
      header_size,
      width,
      count,
    };
    let mut previous: usize = 0;
    for i in 0..count {
      let offset: usize = segment.offset(i);
      if offset <= previous || offset > bytes.len() - first_data {
        return Err(invalid("invalid tuple offset"));
      }
      previous = offset;
    }
    Ok(segment)
  }

  /// Возвращает число кортежей в сегменте.
  pub fn tuple_count(&self) -> usize {
    self.count
  }

  /// Возвращает байты кортежа по индексу, считая с нуля.
  /// Если индекс выходит за границы массива ссылок, возвращает `None`.
  pub fn tuple(&self, index: usize) -> Option<&'a [u8]> {
    self.tuple_range(index).map(|range| &self.bytes[range])
  }

  /// Возвращает байты всего сегмента, включая заголовок и массив ссылок на кортежи.
  pub fn bytes(&self) -> &'a [u8] {
    self.bytes
  }

  fn offset(&self, index: usize) -> usize {
    let start: usize = self.header_size + index * self.width;
    read_small(&self.bytes[start..start + self.width])
  }

  fn tuple_range(&self, index: usize) -> Option<Range<usize>> {
    if index >= self.count {
      return None;
    }
    let previous: usize = if index == 0 {
      0
    } else {
      self.offset(index - 1)
    };
    Some(self.bytes.len() - self.offset(index)..self.bytes.len() - previous)
  }
}

pub(crate) fn check_tuples(size: usize, header_size: usize, tuples: &[&[u8]]) -> io::Result<()> {
  let width: usize = index_width(size);
  let available: usize = size - header_size;
  let overhead: usize = tuples
    .len()
    .checked_mul(width)
    .ok_or_else(|| bad_input("too many tuples"))?;
  let mut used: usize = overhead;
  for tuple in tuples {
    if tuple.is_empty() {
      return Err(bad_input("a tuple must contain at least one byte"));
    }
    used = used
      .checked_add(tuple.len())
      .ok_or_else(|| bad_input("tuples exceed segment"))?;
  }
  if used > available {
    return Err(bad_input("tuples exceed segment"));
  }
  Ok(())
}

pub(crate) fn write_tuples(bytes: &mut [u8], header_size: usize, tuples: &[&[u8]]) {
  let width: usize = index_width(bytes.len());
  let size: usize = bytes.len();
  bytes[header_size..].fill(0);
  SegmentHeader {
    state: SegmentState::Allocated,
    tuple_count: tuples.len() as u32,
  }
  .write(&mut bytes[..header_size], width);
  let mut offset: usize = 0;
  for (i, tuple) in tuples.iter().enumerate() {
    let end: usize = size - offset;
    offset += tuple.len();
    bytes[size - offset..end].copy_from_slice(tuple);
    let slot: usize = header_size + i * width;
    write_small(&mut bytes[slot..slot + width], offset);
  }
}
