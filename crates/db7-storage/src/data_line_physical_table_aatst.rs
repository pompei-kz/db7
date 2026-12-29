//! Проверки версионных сегментов физической таблицы.
//!
//! Покрывают ненативный порядок ID и сохранение адресов после очистки слота.

use db7_fs::MemoryFileSystem;

use super::*;

/// Проверяет линию с ID 0, очистку слота, сохранение соседних адресов и чтение заголовков в порядке байтов линии.
#[tokio::test]
#[rustfmt::skip]
async fn preserves_tuple_addresses_and_line_byte_order_after_reopen() -> io::Result<()> {

  let data_line_id: DataLineId = DataLineId::new(0);
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 8192, fs.clone()));
  let table: PhysicalTable = PhysicalTable::create(fs.directory(), data_line_id, LineOptions::default(), cache.clone()).await?;
  drop(table);

  let order: ByteOrder = if ByteOrder::NATIVE == ByteOrder::LittleEndian {
    ByteOrder::BigEndian
  } else {
    ByteOrder::LittleEndian
  };
  let meta: Box<dyn StorageFile> = fs.open(&fs.directory()
                                              .join("0.meta"),
                                           FileMode::Write).await?;
  meta.write_all_at(10, vec![order as u8]).await?;
  drop(meta);

  let creator: TransactionShortId = TransactionShortId::new(0x0102_0304).unwrap();
  let mut table: PhysicalTable = PhysicalTable::open(fs.directory(), data_line_id, cache.clone()).await?;
  let removed: RowVersionRef = table.append(creator, b"obsolete")
                                    .await?;
  let neighbor: RowVersionRef = table.append(creator, b"neighbor")
                                     .await?;

  //
  //
  table.remove_version(removed)
       .await?;
  let appended: RowVersionRef = table.append(creator, b"appended")
                                     .await?;
  table.flush()
       .await?;
  drop(table);

  let mut table: PhysicalTable = PhysicalTable::open(fs.directory(), data_line_id, cache.clone()).await?;
  let empty: Option<(RowVersionHeader_DATA, Vec<u8>)> = table.read_slot(removed)
                                                             .await?;
  let (mut header, body): (RowVersionHeader_DATA, Vec<u8>) = table.read(neighbor)
                                                                  .await?;
  header.invalidated_by_transaction_id = TransactionShortId::new(0x1112_1314);
  table.write_header(neighbor, header)
       .await?;
  table.flush()
       .await?;
  drop(table);

  let table: PhysicalTable = PhysicalTable::open(fs.directory(), data_line_id, cache).await?;
  let missing: Option<io::Error> = table.read(removed)
                                        .await
                                        .err();
  let (updated, _): (RowVersionHeader_DATA, Vec<u8>) = table.read(neighbor)
                                                            .await?;
  let stored: [u8; 8] = table.read_segment(Data, neighbor.segment, |segment: Segment<'_>| {
                               segment.tuple(neighbor.tuple_index)
                                      .unwrap()[..8]
                                                    .try_into()
                                                    .unwrap()
                             })
                             .await?;
  //
  //

  assert_eq!(empty, None);
  let missing: io::Error = missing.unwrap();
  let detail: &db7_err::DbError = db7_err::find_db_error(&missing).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::RowVersionSlotIsEmpty);
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Unsigned { name: "tuple_index", value: removed.tuple_index as u64 }));
  assert_eq!(neighbor.data_line_id, data_line_id);
  assert_eq!(neighbor.tuple_index, 1);
  assert_eq!(appended.tuple_index, 2);
  assert_eq!(body, b"neighbor");

  let expected: [u8; 8] = match order {
    ByteOrder::LittleEndian => [4, 3, 2, 1, 0x14, 0x13, 0x12, 0x11],
    ByteOrder::BigEndian => [1, 2, 3, 4, 0x11, 0x12, 0x13, 0x14],
  };
  assert_eq!(updated, header);
  assert_eq!(stored, expected);
  Ok(())
}
