//! Проверки линий данных на примере физических таблиц.
//!
//! Используют файловую систему в памяти для проверки повторного открытия, восстановления свободных списков и чтения кортежей.

use std::{io, path::PathBuf, sync::Arc};

use db7_fs::{FileMode, FileSystem, MemoryFileSystem};

use crate::{
  DataLineId, LineOptions, PhysicalTable,
  PhysicalTableSegmentSet::{Appendix, Data},
  SegmentCacheMirror, SegmentIndex,
};

#[path = "data_line_for_tests.rs"]
mod support;

use support::options;

/// Проверяет относительный путь сегмента и переиспользование свободных сегментов DATA и APPENDIX после повторного открытия.
#[tokio::test]
#[rustfmt::skip]
async fn reuses_empty_segments_independently_after_reopen() -> io::Result<()> {

  let fs: Arc<MemoryFileSystem> = Arc::default();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 2048, fs.clone()));

  let expected_structure: PathBuf = fs.directory()
                                      .join("75.struct");

  //
  //
  let mut table: PhysicalTable = PhysicalTable::create(fs.directory(), DataLineId::new(75), options(), cache.clone()).await?;
  let structure_path: PathBuf = table.structure_path();
  let initial_head: Option<SegmentIndex> = table.line()
                                                .free_head(Data)?;
  let segment_path: PathBuf = table.line()
                                   .key(table.line()
                                             .set_position(Data)?,
                                        SegmentIndex(0))
                                   .path;
  let mut allocated: Vec<SegmentIndex> = Vec::new();
  for set in [Data, Appendix] {
    for _ in 0..3 {
      allocated.push(table.allocate_segment(set)
                          .await?);
    }
  }
  let data_size: u64 = fs.open(&fs.directory()
                                  .join("75.0"),
                               FileMode::Read).await?
                         .size_bytes().await?;
  let appendix_size: u64 = fs.open(&fs.directory()
                                      .join("75.appendix.1"),
                                   FileMode::Read).await?
                             .size_bytes().await?;
  table.release_segment(Data, SegmentIndex(0))
       .await?;
  table.release_segment(Data, SegmentIndex(2))
       .await?;
  table.release_segment(Appendix, SegmentIndex(1))
       .await?;
  let duplicate_release: io::Result<()> = table.release_segment(Data, SegmentIndex(2))
                                               .await;
  table.flush()
       .await?;
  drop(table);

  let meta: Vec<u8> = fs.read(fs.directory()
                                .join("75.meta"))?;
  let mut table: PhysicalTable = PhysicalTable::open(fs.directory(), DataLineId::new(75), cache).await?;
  let reused: [SegmentIndex; 3] = [table.allocate_segment(Data)
                                        .await?,
                                   table.allocate_segment(Appendix)
                                        .await?,
                                   table.allocate_segment(Data)
                                        .await?];
  let data_size_after_reuse: u64 = fs.open(&fs.directory()
                                              .join("75.1"),
                                           FileMode::Read).await?
                                     .size_bytes().await?;
  let appendix_size_after_reuse: u64 = fs.open(&fs.directory()
                                                  .join("75.appendix.0"),
                                               FileMode::Read).await?
                                         .size_bytes().await?;
  let extended: SegmentIndex = table.allocate_segment(Data)
                                    .await?;
  let data_size_after_extension: u64 = fs.open(&fs.directory()
                                                  .join("75.1"),
                                               FileMode::Read).await?
                                         .size_bytes().await?;
  //
  //

  assert_eq!(structure_path, expected_structure);
  assert_eq!(table.id(), DataLineId::new(75));
  assert!(table.has_row_versions());
  assert_eq!(segment_path, PathBuf::from("75.0"));
  assert_eq!(initial_head, None);

  assert_eq!(allocated, [0, 1, 2, 0, 1, 2].map(SegmentIndex));
  assert_eq!(data_size, 2048);
  assert_eq!(appendix_size, 1024);

  assert!(duplicate_release.is_err());

  assert_eq!(&meta[13..21], &2u64.to_le_bytes());
  assert_eq!(&meta[21..29], &1u64.to_le_bytes());

  assert_eq!(reused, [2, 1, 0].map(SegmentIndex));
  assert_eq!(data_size_after_reuse, 1024);
  assert_eq!(appendix_size_after_reuse, 2048);

  assert_eq!(extended, SegmentIndex(3));
  assert_eq!(data_size_after_extension, 2048);
  Ok(())
}

/// Проверяет запись и чтение кортежей после повторного открытия при обеих ширинах ссылок, отказ при переполнении и запрет освобождения непустого сегмента.
#[tokio::test]
#[rustfmt::skip]
async fn writes_and_reads_packed_tuples_and_rejects_nonempty_release() -> io::Result<()> {

  for size in [65_536, 131_072] {
    let fs: Arc<MemoryFileSystem> = Arc::default();
    let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref()).await?);
    let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, size, fs.clone()));

    let mut table: PhysicalTable = PhysicalTable::create(fs.directory(),
                                                         DataLineId::new(75),
                                                         LineOptions { segment_size_bytes: size as u32, ..options() },
                                                         cache.clone()).await?;
    let index: SegmentIndex = table.allocate_segment(Data)
                                   .await?;

    let large: Vec<u8> = vec![7; size / 2 + 10];
    let oversized: Vec<u8> = vec![0; size];

    //
    //
    table.write_tuples(Data, index, &[b"first", &large, b"last"])
         .await?;
    let release: io::Result<()> = table.release_segment(Data, index)
                                       .await;
    let oversized_write: io::Result<()> = table.write_tuples(Data, index, &[&oversized])
                                               .await;
    table.flush()
         .await?;
    drop(table);
    let table: PhysicalTable = PhysicalTable::open(fs.directory(), DataLineId::new(75), cache).await?;
    let (count, tuples): (usize, [Option<Vec<u8>>; 4]) = table.read_segment(Data, index, |segment: crate::Segment<'_>| {
                                                                (segment.tuple_count(),
                                                                 [0, 1, 2, 3].map(|i: usize| {
                                                                               segment.tuple(i)
                                                                                      .map(<[u8]>::to_vec)
                                                                             }))
                                                              })
                                                              .await?;
    //
    //

    assert!(release.is_err());
    assert!(oversized_write.is_err());

    assert_eq!(count, 3);
    assert_eq!(tuples.each_ref()
                     .map(|tuple: &Option<Vec<u8>>| tuple.as_deref()),
               [Some(b"first".as_slice()), Some(large.as_slice()), Some(b"last".as_slice()), None]);
  }
  Ok(())
}

/// Проверяет, что открытие линии восстанавливает список с циклом и потерянным свободным сегментом, сохраняя выделенные сегменты.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn open__rebuilds_orphaned_and_cyclic_free_lists_without_reusing_allocated_segments() -> io::Result<()> {

  let fs: Arc<MemoryFileSystem> = Arc::default();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));

  let mut table: PhysicalTable = PhysicalTable::create(fs.directory(), DataLineId::new(4), options(), cache.clone()).await?;
  for _ in 0..3 {
    table.allocate_segment(Data)
         .await?;
  }
  table.release_segment(Data, SegmentIndex(0))
       .await?;
  table.release_segment(Data, SegmentIndex(2))
       .await?;
  drop(table);

  // Simulates a synced free header with a stale head, and a bad next pointer at segment 0.
  let meta_path: PathBuf = fs.directory()
                             .join("4.meta");
  let mut meta: Vec<u8> = fs.read(&meta_path)?;
  meta[13..21].copy_from_slice(&0u64.to_le_bytes());
  fs.write(meta_path, meta)?;

  let file: PathBuf = fs.directory()
                        .join("4.0");
  let mut bytes: Vec<u8> = fs.read(&file)?;
  bytes[1..9].copy_from_slice(&0u64.to_le_bytes());
  fs.write(file, bytes)?;

  //
  //
  let mut table: PhysicalTable = PhysicalTable::open(fs.directory(), DataLineId::new(4), cache).await?;
  let allocated: [SegmentIndex; 3] = [table.allocate_segment(Data)
                                           .await?,
                                      table.allocate_segment(Data)
                                           .await?,
                                      table.allocate_segment(Data)
                                           .await?];
  //
  //

  assert_eq!(allocated, [2, 0, 3].map(SegmentIndex));
  Ok(())
}

/// Проверяет отказ при повторном открытии занятой линии и при чтении усечённого файла метаданных.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
async fn open__rejects_simultaneous_ownership_and_truncated_meta() -> io::Result<()> {

  let fs: Arc<MemoryFileSystem> = Arc::default();
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref()).await?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 1024, fs.clone()));

  let table: PhysicalTable = PhysicalTable::create(fs.directory(), DataLineId::new(1), options(), cache.clone()).await?;

  //
  //
  let duplicate_error: Option<io::Error> = PhysicalTable::open(fs.directory()
                                                                 .join("."),
                                                               DataLineId::new(1),
                                                               cache.clone()).await
                                                                             .err();
  drop(table);
  fs.open(&fs.directory()
             .join("1.meta"),
          FileMode::Write).await?
    .set_len(21).await?;
  let truncated: io::Result<PhysicalTable> = PhysicalTable::open(fs.directory(), DataLineId::new(1), cache).await;
  //
  //

  assert!(duplicate_error.is_some());
  assert!(truncated.is_err());
  Ok(())
}

/// Проверяет соответствие кодов порядка байтов формату метаданных и отказ при неизвестном коде.
#[test]
fn metadata_preserves_byte_order_codes() -> io::Result<()> {
  let meta: super::DataLineMeta = super::DataLineMeta { struct_type: 1,
                                                        segment_size_bytes: 1024,
                                                        segment_count_on_file: 2,
                                                        data_byte_order: db7_common::ByteOrder::LittleEndian,
                                                        segment_header_size_bytes: 12 };

  //
  //
  let little: [u8; super::META_PREFIX_BYTES] = meta.encode();
  let big: [u8; super::META_PREFIX_BYTES] = super::DataLineMeta { data_byte_order: db7_common::ByteOrder::BigEndian, ..meta }.encode();
  let mut unknown: [u8; super::META_PREFIX_BYTES] = little;
  unknown[10] = 2;
  let error: io::Error = super::DataLineMeta::decode(unknown).unwrap_err();
  //
  //

  assert_eq!(little[10], 0);
  assert_eq!(big[10], 1);
  assert_eq!(super::DataLineMeta::decode(little)?.data_byte_order,
             db7_common::ByteOrder::LittleEndian);
  assert_eq!(super::DataLineMeta::decode(big)?.data_byte_order, db7_common::ByteOrder::BigEndian);

  assert_eq!(error.kind(), io::ErrorKind::InvalidData);
  Ok(())
}
