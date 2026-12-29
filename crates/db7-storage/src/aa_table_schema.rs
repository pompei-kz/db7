//! Структурное описание колонок физической таблицы.
//!
//! Читает и кодирует схему и значения кортежей по единой раскладке. Поддерживает знаковые 32-битные числа и NULL.

use db7_err::p;

use std::io;

use db7_common::ByteOrder;

const INT_TYPE_CODE: u16 = 3;
const TYPE_PARAMS_BYTES: usize = 16;
const _: () = assert!(size_of::<SchemaHeader_DATA>() == 4);
const _: () = assert!(size_of::<ColumnDescriptor_DATA>() == 18);
const _: () = assert!(size_of::<IntColumnParams_DATA>() == TYPE_PARAMS_BYTES);

/// Тип колонки, используемый при формировании её дескриптора и значения.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub enum ColumnType {

  /// Знаковое четырёхбайтовое целое число.
  Int32,
}

/// Типизированное значение одной колонки при записи кортежа.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub enum ColumnValue {

  /// Отсутствующее значение.
  Null,

  /// Знаковое четырёхбайтовое целое число.
  Int32(i32),
}

/// Описание колонок в порядке их расположения в кортеже.
#[rustfmt::skip]
pub struct TableSchema<'a> {

  /// Типы колонок физической таблицы.
  columns: &'a [ColumnType],
}

/// Заголовок файла описания колонок.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct SchemaHeader_DATA {

  /// Число дескрипторов.
  column_count: u16,

  /// Размер одного дескриптора.
  entry_size_bytes: u16,
}

/// Дескриптор одной колонки в файле структуры.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct ColumnDescriptor_DATA {

  /// Код типа колонки.
  type_code: u16,

  /// Параметры типа с нулевым резервом.
  type_params: [u8; TYPE_PARAMS_BYTES],
}

/// Параметры целочисленной колонки.
#[repr(C, packed)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct IntColumnParams_DATA {

  /// Ширина целого в байтах.
  size_bytes: u8,

  /// Код знаковости.
  signed: u8,

  /// Зарезервированные байты.
  reserved: [u8; 14],
}

/// Флаги тела кортежа.
#[bitfield_struct::bitfield(u8)]
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct Tuple_FLAGS {

  /// Тело содержит карту присутствующих значений.
  has_null_bitmap: bool,

  /// Зарезервированные биты.
  #[bits(7)]
  reserved: u8,
}

/// Области перед значениями колонок в теле кортежа.
#[rustfmt::skip]
#[allow(non_camel_case_types, reason = "project convention for binary representations")]
struct TupleHeader_DATA {

  /// Биты присутствия значений. Пустая карта означает, что все значения присутствуют.
  null_bitmap: Vec<u8>,

  /// Конечные смещения значений от начала их области.
  end_offsets: Vec<u32>,
}

impl SchemaHeader_DATA {
  fn convert(self) -> Self {
    let Self { column_count, entry_size_bytes }: Self = self;
    Self { column_count: column_count.to_le(), entry_size_bytes: entry_size_bytes.to_le() }
  }

  fn read(bytes: &[u8]) -> io::Result<(Self, &[u8])> {
    let (header, entries): (&[u8], &[u8]) =
      bytes.split_at_checked(size_of::<Self>())
           .ok_or_else(|| {
             db7_err::with_parameters(invalid(p!(MvQL1bN9ZO),
                                              db7_err::ErrorCode::IncompleteSchemaHeader,
                                              "incomplete schema header"),
                                      [db7_err::ErrorParameter::Unsigned { name: "actual_size", value: bytes.len() as u64 },
                                       db7_err::ErrorParameter::Unsigned { name: "required_size", value: size_of::<Self>() as u64 }])
           })?;
    let disk: Self = bytemuck::pod_read_unaligned(header);
    Ok((disk.convert(), entries))
  }

  fn write(self, output: &mut Vec<u8>) {
    output.extend_from_slice(bytemuck::bytes_of(&self.convert()));
  }
}

impl ColumnDescriptor_DATA {
  const SIZE_BYTES: u16 = size_of::<Self>() as u16;

  fn from_type(column: ColumnType) -> Self {
    match column {
      ColumnType::Int32 => {
        let parameters: IntColumnParams_DATA = IntColumnParams_DATA { size_bytes: 4, signed: 1, reserved: [0; 14] };
        Self { type_code: INT_TYPE_CODE, type_params: bytemuck::cast(parameters) }
      }
    }
  }

  fn convert(self) -> Self {
    let Self { type_code, type_params }: Self = self;
    Self { type_code: type_code.to_le(), type_params }
  }

  fn read_type(entry: &[u8]) -> io::Result<ColumnType> {
    let disk: Self = bytemuck::pod_read_unaligned(entry);
    let stored: Self = disk.convert();
    let int32: Self = Self::from_type(ColumnType::Int32);
    if stored.type_code == int32.type_code && stored.type_params == int32.type_params {
      Ok(ColumnType::Int32)
    } else {
      Err(db7_err::with_parameter(db7_err::new(p!(fJLVPAi3qN),
                                               db7_err::ErrorCode::UnsupportedColumnDescriptor,
                                               io::ErrorKind::Unsupported,
                                               "unsupported column descriptor"),
                                  db7_err::ErrorParameter::Unsigned { name: "type_code",
                                                                      value: stored.type_code
                                                                                   .into() }))
    }
  }

  fn write(self, output: &mut Vec<u8>) {
    output.extend_from_slice(bytemuck::bytes_of(&self.convert()));
  }
}

impl TupleHeader_DATA {
  fn read(bytes: &[u8], count: usize) -> io::Result<(Self, &[u8])> {
    let (&flags, remaining): (&u8, &[u8]) =
      bytes.split_first()
           .ok_or_else(|| {
             db7_err::with_parameter(invalid(p!(ro79Zud4md), db7_err::ErrorCode::MissingTupleFlags, "missing tuple flags"),
                                     db7_err::ErrorParameter::Unsigned { name: "actual_size", value: bytes.len() as u64 })
           })?;
    let flags: Tuple_FLAGS = Tuple_FLAGS::from_bits(flags);
    if flags.reserved() != 0 {
      return Err(db7_err::with_parameter(invalid(p!(icM3NUHAYX), db7_err::ErrorCode::InvalidTupleFlags, "invalid tuple flags"),
                                         db7_err::ErrorParameter::Unsigned { name: "flags",
                                                                             value: flags.into_bits()
                                                                                         .into() }));
    }

    let bitmap_size: usize = if flags.has_null_bitmap() { count.div_ceil(8) } else { 0 };
    let (bitmap, remaining): (&[u8], &[u8]) =
      remaining.split_at_checked(bitmap_size)
               .ok_or_else(|| {
                 db7_err::with_parameters(invalid(p!(MfUhM5ZUBn),
                                                  db7_err::ErrorCode::IncompleteTupleNullBitmap,
                                                  "incomplete tuple null bitmap"),
                                          [db7_err::ErrorParameter::Unsigned { name: "expected_size", value: bitmap_size as u64 },
                                           db7_err::ErrorParameter::Unsigned { name: "actual_size", value: remaining.len() as u64 }])
               })?;
    let (offsets, data): (&[u8], &[u8]) =
      remaining.split_at_checked(count * 4)
               .ok_or_else(|| {
                 db7_err::with_parameters(invalid(p!(MdZCi3Ut4q),
                                                  db7_err::ErrorCode::IncompleteTupleOffsets,
                                                  "incomplete tuple offsets"),
                                          [db7_err::ErrorParameter::Unsigned { name: "expected_size", value: (count * 4) as u64 },
                                           db7_err::ErrorParameter::Unsigned { name: "actual_size", value: remaining.len() as u64 }])
               })?;
    let end_offsets: Vec<u32> = offsets.as_chunks::<4>()
                                       .0
                                       .iter()
                                       .map(|bytes: &[u8; 4]| u32::from_le(bytemuck::cast(*bytes)))
                                       .collect();
    Ok((Self { null_bitmap: bitmap.to_vec(), end_offsets }, data))
  }

  fn write(&self, output: &mut Vec<u8>) {
    let flags: Tuple_FLAGS = Tuple_FLAGS::new().with_has_null_bitmap(!self.null_bitmap
                                                                          .is_empty());
    output.push(flags.into_bits());
    output.extend_from_slice(&self.null_bitmap);
    for offset in &self.end_offsets {
      output.extend_from_slice(bytemuck::bytes_of(&offset.to_le()));
    }
  }
}

impl TableSchema<'_> {
  /// Создаёт схему из типов колонок в порядке их следования.
  pub const fn new(columns: &[ColumnType]) -> TableSchema<'_> {
    TableSchema { columns }
  }

  /// Кодирует описание колонок в формате файла `<id>.struct`.
  pub fn encode(&self) -> io::Result<Vec<u8>> {
    let column_count: u16 = self.column_count()?;
    let header: SchemaHeader_DATA = SchemaHeader_DATA { column_count, entry_size_bytes: ColumnDescriptor_DATA::SIZE_BYTES };
    let mut output: Vec<u8> = Vec::new();
    header.write(&mut output);
    for &column in self.columns {
      ColumnDescriptor_DATA::from_type(column).write(&mut output);
    }
    Ok(output)
  }

  /// Читает типы колонок из файла `<id>.struct`.
  /// Возвращает ошибку для повреждённой схемы или неподдерживаемого типа.
  pub fn decode_columns(bytes: &[u8]) -> io::Result<Vec<ColumnType>> {
    let (header, entries): (SchemaHeader_DATA, &[u8]) = SchemaHeader_DATA::read(bytes)?;
    let size: usize = usize::from(ColumnDescriptor_DATA::SIZE_BYTES);
    if usize::from(header.entry_size_bytes) != size || entries.len() != usize::from(header.column_count) * size {
      return Err(db7_err::with_parameters(invalid(p!(ZH84HC5JGa),
                                                  db7_err::ErrorCode::InvalidSchemaDescriptorSizeOrCount,
                                                  "invalid schema descriptor size or count"),
                                          [db7_err::ErrorParameter::Unsigned { name: "entry_size",
                                                                               value: header.entry_size_bytes
                                                                                            .into() },
                                           db7_err::ErrorParameter::Unsigned { name: "expected_entry_size", value: size as u64 },
                                           db7_err::ErrorParameter::Unsigned { name: "column_count",
                                                                               value: header.column_count
                                                                                            .into() },
                                           db7_err::ErrorParameter::Unsigned { name: "entries_size", value: entries.len() as u64 }]));
    }
    entries.chunks_exact(size)
           .map(ColumnDescriptor_DATA::read_type)
           .collect()
  }

  /// Кодирует тело кортежа. Порядок байтов чисел берётся из метаданных линии.
  /// Возвращает ошибку при несовпадении числа значений и колонок.
  pub fn encode_tuple_body(&self, order: ByteOrder, values: &[ColumnValue]) -> io::Result<Vec<u8>> {
    let count: usize = usize::from(self.column_count()?);
    if count != values.len() {
      return Err(db7_err::with_parameters(db7_err::new(p!(w1Tx177hl3),
                                                       db7_err::ErrorCode::TupleValueCountDiffersFromSchema,
                                                       io::ErrorKind::InvalidInput,
                                                       "tuple value count differs from schema"),
                                          [db7_err::ErrorParameter::Unsigned { name: "expected_columns", value: count as u64 },
                                           db7_err::ErrorParameter::Unsigned { name: "actual_values", value: values.len() as u64 }]));
    }

    let mut header: TupleHeader_DATA = TupleHeader_DATA { null_bitmap: if values.contains(&ColumnValue::Null) {
                                                            vec![0; count.div_ceil(8)]
                                                          } else {
                                                            Vec::new()
                                                          },
                                                          end_offsets: Vec::with_capacity(count) };
    let mut data: Vec<u8> = Vec::new();
    for (index, (&column, &value)) in self.columns
                                          .iter()
                                          .zip(values)
                                          .enumerate()
    {
      match (column, value) {
        (_, ColumnValue::Null) => (),
        (ColumnType::Int32, ColumnValue::Int32(number)) => {
          let encoded: i32 = order.convert_i32(number);
          data.extend_from_slice(bytemuck::bytes_of(&encoded));
          if !header.null_bitmap
                    .is_empty()
          {
            header.null_bitmap[index / 8] |= 1 << (index % 8);
          }
        }
      }
      let end: u32 = u32::try_from(data.len()).map_err(|error: std::num::TryFromIntError| {
                                                db7_err::with_parameters(db7_err::reclassify(p!(aOmOKhzUj6),
                                                                                             db7_err::ErrorCode::TupleDataExceedsU32,
                                                                                             io::ErrorKind::InvalidInput,
                                                                                             "tuple data exceeds u32",
                                                                                             io::Error::new(io::ErrorKind::InvalidInput,
                                                                                                            error)),
                                                                         [db7_err::ErrorParameter::Unsigned { name: "column_index",
                                                                                                              value: index as u64 },
                                                                          db7_err::ErrorParameter::Unsigned { name: "data_size",
                                                                                                              value: data.len() as u64 }])
                                              })?;
      header.end_offsets
            .push(end);
    }

    let mut output: Vec<u8> = Vec::new();
    header.write(&mut output);
    output.extend_from_slice(&data);
    Ok(output)
  }

  /// Читает значения из тела кортежа по схеме и порядку байтов линии.
  /// Проверяет границы значений, их длину и согласованность с картой NULL.
  pub fn decode_tuple_body(&self, order: ByteOrder, bytes: &[u8]) -> io::Result<Vec<ColumnValue>> {
    let count: usize = usize::from(self.column_count()?);
    let (header, data): (TupleHeader_DATA, &[u8]) = TupleHeader_DATA::read(bytes, count)?;
    let mut start: usize = 0;
    let mut values: Vec<ColumnValue> = Vec::with_capacity(count);
    for (index, (&column, &end)) in self.columns
                                        .iter()
                                        .zip(&header.end_offsets)
                                        .enumerate()
    {
      let end: usize = end as usize;
      let field: &[u8] = data.get(start..end)
                             .ok_or_else(|| {
                               db7_err::with_parameters(invalid(p!(qeLV6vNwp5),
                                                                db7_err::ErrorCode::InvalidTupleFieldOffsets,
                                                                "invalid tuple field offsets"),
                                                        [db7_err::ErrorParameter::Unsigned { name: "column_index", value: index as u64 },
                                                         db7_err::ErrorParameter::Unsigned { name: "start", value: start as u64 },
                                                         db7_err::ErrorParameter::Unsigned { name: "end", value: end as u64 },
                                                         db7_err::ErrorParameter::Unsigned { name: "data_size", value: data.len() as u64 }])
                             })?;
      let present: bool = header.null_bitmap
                                .is_empty()
                          || header.null_bitmap[index / 8] & (1 << (index % 8)) != 0;
      let value: ColumnValue = match (column, present) {
        (_, false) if field.is_empty() => ColumnValue::Null,
        (ColumnType::Int32, true) if field.len() == 4 => ColumnValue::Int32(order.convert_i32(bytemuck::pod_read_unaligned(field))),
        _ => {
          return Err(db7_err::with_parameters(invalid(p!(JzMSlakt7F),
                                                      db7_err::ErrorCode::InvalidTupleFieldLength,
                                                      "invalid tuple field length"),
                                              [db7_err::ErrorParameter::Unsigned { name: "column_index", value: index as u64 },
                                               db7_err::ErrorParameter::Unsigned { name: "field_size", value: field.len() as u64 }]));
        }
      };
      values.push(value);
      start = end;
    }
    if start != data.len() {
      return Err(db7_err::with_parameters(invalid(p!(tyYSPXOrAx),
                                                  db7_err::ErrorCode::UnexpectedBytesAfterTupleFields,
                                                  "unexpected bytes after tuple fields"),
                                          [db7_err::ErrorParameter::Unsigned { name: "consumed_size", value: start as u64 },
                                           db7_err::ErrorParameter::Unsigned { name: "data_size", value: data.len() as u64 }]));
    }
    Ok(values)
  }

  fn column_count(&self) -> io::Result<u16> {
    u16::try_from(self.columns
                      .len()).map_err(|error: std::num::TryFromIntError| {
                               db7_err::with_parameter(db7_err::reclassify(p!(uECkswIJwS),
                                                                           db7_err::ErrorCode::TooManyTableColumns,
                                                                           io::ErrorKind::InvalidInput,
                                                                           "too many table columns",
                                                                           io::Error::new(io::ErrorKind::InvalidInput, error)),
                                                       db7_err::ErrorParameter::Unsigned { name: "column_count",
                                                                                           value: self.columns
                                                                                                      .len()
                                                                                                  as u64 })
                             })
  }
}

fn invalid(place_id: db7_err::PlaceId, code: db7_err::ErrorCode, message: &'static str) -> io::Error {
  db7_err::new(place_id, code, io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
#[path = "aa_table_schema_aatst.rs"]
mod tests;
