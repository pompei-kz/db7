//! Проверки Зеркала Кеширования Сегментов.
//!
//! Используют файловую систему в памяти и проверяют совместный доступ, ожидание памяти, порядок вытеснения и обработку ошибок.

use super::*;
use db7_fs::MemoryFileSystem;
use std::time::Duration;
use tokio::time::timeout;

#[path = "segment_cache_mirror_for_tests.rs"]
mod support;

use support::key;

/// Проверяет, что одновременные запросы используют один слот, а загрузка другого сегмента ждёт освобождения памяти.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn get__shares_slot_and_waits_for_budget() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let path: PathBuf = fs.directory()
                        .join("segments");
  fs.write(&path, [1, 2, 3, 4, 5, 6, 7, 8])?;
  let owner: Arc<dyn StorageFile> = Arc::from(fs.open(&path, FileMode::Read)?);

  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref())?);

  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 4, fs.clone()));
  let first: SegmentKey = key(0);
  let second: SegmentKey = key(4);

  //
  //
  let (one, two): (io::Result<Pin>, io::Result<Pin>) = tokio::join!(cache.get(&first, 4, &owner), cache.get(&first, 4, &owner));
  let one: Pin = one?;
  let two: Pin = two?;
  let shared_slot: bool = Arc::ptr_eq(one.slot
                                         .as_ref()
                                         .unwrap(),
                                      two.slot
                                         .as_ref()
                                         .unwrap());
  let pinned_bytes: usize = cache.bytes_in_use();
  let waiting: bool = timeout(Duration::from_millis(20), cache.get(&second, 4, &owner)).await
                                                                                       .is_err();
  drop((one, two));
  let pin: Pin = timeout(Duration::from_secs(2), cache.get(&second, 4, &owner)).await
                                                                               .map_err(io::Error::other)??;
  let loaded: Vec<u8> = pin.read(|bytes: &[u8]| bytes.to_vec())
                           .await;
  //
  //

  assert!(shared_slot);
  assert_eq!(pinned_bytes, 4);

  assert!(waiting);
  assert_eq!(loaded, [5, 6, 7, 8]);
  assert_eq!(cache.bytes_in_use(), 4);
  Ok(())
}

/// Проверяет вытеснение менее востребованного слота и запись изменённых байтов на исходное смещение в файле.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn get__evicts_less_used_slot_and_writes_dirty_bytes_at_its_offset() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let path: PathBuf = fs.directory()
                        .join("segments");
  fs.write(&path, [0; 12])?;
  let owner: Arc<dyn StorageFile> = Arc::from(fs.open(&path, FileMode::Read)?);

  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref())?);

  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 8, fs.clone()));
  let first: SegmentKey = key(0);
  let second: SegmentKey = key(4);
  let third: SegmentKey = key(8);

  for _ in 0..4 {
    drop(cache.get(&first, 4, &owner)
              .await?);
  }
  cache.get(&second, 4, &owner)
       .await?
       .modify(|bytes: &mut [u8]| bytes.copy_from_slice(&[7; 4]))
       .await;

  //
  //
  drop(cache.get(&third, 4, &owner)
            .await?);
  //
  //

  assert!(cache.index()
               .entries
               .contains_key(&first));
  assert!(!cache.index()
                .entries
                .contains_key(&second));

  assert_eq!(fs.read(path)?, [0, 0, 0, 0, 7, 7, 7, 7, 0, 0, 0, 0]);
  Ok(())
}

/// Проверяет возврат резерва после ошибки чтения и сохранение изменённого слота после ошибки обратной записи.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn get__keeps_dirty_slots_and_releases_failed_read_reservations() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let path: PathBuf = fs.directory()
                        .join("segments");
  fs.write(&path, [0; 8])?;
  let owner: Arc<dyn StorageFile> = Arc::from(fs.open(&path, FileMode::Read)?);

  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref())?);

  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 4, fs.clone()));
  let first: SegmentKey = key(0);
  let second: SegmentKey = key(4);
  let beyond_end: SegmentKey = key(8);

  let moved: PathBuf = fs.directory()
                         .join("moved");

  //
  //
  let failed_read: Option<io::Error> = cache.get(&beyond_end, 4, &owner)
                                            .await
                                            .err();
  let bytes_after_failed_read: usize = cache.bytes_in_use();
  cache.get(&first, 4, &owner)
       .await?
       .modify(|bytes: &mut [u8]| bytes.fill(9))
       .await;
  fs.rename(&path, &moved)?;
  let failed_eviction: Option<io::Error> = cache.get(&second, 4, &owner)
                                                .await
                                                .err();
  let pin: Pin = cache.get(&first, 4, &owner)
                      .await?;
  let still_dirty: bool = pin.slot
                             .as_ref()
                             .unwrap()
                             .data
                             .read()
                             .await
                             .dirty;
  drop(pin);
  fs.rename(moved, &path)?;
  drop(cache.get(&second, 4, &owner)
            .await?);
  //
  //

  assert!(failed_read.is_some());
  assert_eq!(bytes_after_failed_read, 0);

  assert!(failed_eviction.is_some());
  assert!(still_dirty);
  assert_eq!(fs.read(path)?, [9, 9, 9, 9, 0, 0, 0, 0]);
  Ok(())
}

/// Проверяет, что отмена загрузки освобождает резерв, а отмена вытеснения возвращает изменённый слот в кеш.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn request__releases_reservations_and_restores_candidates_when_cancelled() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let path: PathBuf = fs.directory()
                        .join("segments");
  fs.write(&path, [0; 8])?;
  let owner: Arc<dyn StorageFile> = Arc::from(fs.open(&path, FileMode::Read)?);

  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref())?);

  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, 4, fs.clone()));
  let first: SegmentKey = key(0);
  let second: SegmentKey = key(4);

  //
  //
  let cancelled_load: Request = cache.request(&first, 4);
  let was_loading: bool = matches!(&cancelled_load, Request::Load(_));
  drop(cancelled_load);
  let reserved_after_cancel: usize = cache.bytes_in_use();
  let pin: Pin = cache.get(&first, 4, &owner)
                      .await?;
  pin.modify(|bytes: &mut [u8]| bytes.fill(3))
     .await;
  drop(pin);
  let cancelled_eviction: Request = cache.request(&second, 4);
  let was_evicting: bool = matches!(&cancelled_eviction, Request::Evict(_));
  drop(cancelled_eviction);
  let pin: Pin = cache.get(&first, 4, &owner)
                      .await?;
  let still_dirty: bool = pin.slot
                             .as_ref()
                             .unwrap()
                             .data
                             .read()
                             .await
                             .dirty;
  drop(pin);
  let loaded: io::Result<Pin> = timeout(Duration::from_secs(2), cache.get(&second, 4, &owner)).await
                                                                                              .map_err(io::Error::other)?;
  //
  //

  assert!(was_loading);
  assert_eq!(reserved_after_cancel, 0);

  assert!(was_evicting);
  assert!(still_dirty);
  assert!(loaded.is_ok());
  Ok(())
}

/// Проверяет, что при равном числе обращений вытесняется слот, использованный раньше остальных.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn get__evicts_oldest_slot_when_access_counts_match() -> io::Result<()> {
  // Создаём отдельную файловую систему в памяти с каталогом для тестового файла.
  let fs: Arc<MemoryFileSystem> = Arc::default();

  // Собираем путь к файлу сегментов внутри временного каталога.
  let path: PathBuf = fs.directory()
                        .join("segments");

  // Записываем 12 нулевых байтов, по 4 байта на каждый из трёх сегментов.
  fs.write(&path, [0; 12])?;

  // Открываем файл для чтения и помещаем его в Arc для совместного владения.
  let owner: Arc<dyn StorageFile> = Arc::from(fs.open(&path, FileMode::Read)?);

  // Задаём лимит памяти в 8 байт, чтобы в зеркало помещались только два сегмента по 4 байта.
  let segment_memory_limit_bytes: usize = 8;
  // Создаём зеркало с заданным лимитом памяти.
  let database: Arc<db7_database::Database> = Arc::new(db7_database::Database::open_or_new(fs.directory(), fs.as_ref())?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database, segment_memory_limit_bytes, fs.clone()));

  // Формируем ключ сегмента со смещением 0, который загрузим первым.
  let older: SegmentKey = key(0);

  // Формируем ключ сегмента со смещением 4, который загрузим вторым.
  let newer: SegmentKey = key(4);
  // Формируем ключ третьего сегмента со смещением 8.
  let incoming: SegmentKey = key(8);

  // Загружаем первый сегмент и сохраняем дескриптор закреплённого слота.
  let older_pin: Pin = cache.get(&older, 4, &owner)
                            .await?;
  // Загружаем второй сегмент. К каждому из двух сегментов теперь обратились по одному разу.
  let newer_pin: Pin = cache.get(&newer, 4, &owner)
                            .await?;

  // Освобождаем дескриптор, чтобы второй слот можно было вытеснить.
  drop(newer_pin);
  // Освобождаем дескриптор, чтобы первый слот тоже можно было вытеснить.
  drop(older_pin);

  //
  //
  // Загружаем третий сегмент, вынуждая зеркало вытеснить один из двух слотов.
  let incoming_pin: Pin = cache.get(&incoming, 4, &owner)
                               .await?;
  drop(incoming_pin); // Освобождаем дескриптор загруженного сегмента.
  //
  //

  // Проверяем, что из индекса исчез сегмент, загруженный первым.
  assert!(!cache.index()
                .entries
                .contains_key(&older));

  // Проверяем, что сегмент, загруженный вторым, остался в индексе.
  assert!(cache.index()
               .entries
               .contains_key(&newer));

  // Завершаем тест успешно, если операции ввода-вывода и проверки прошли.
  Ok(())
}

/// Проверяет, что путь с выходом из корня БД отклоняется до резервирования памяти под сегмент.
#[tokio::test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
async fn get__rejects_path_outside_database_root() -> io::Result<()> {
  let fs: Arc<MemoryFileSystem> = Arc::default();
  let path: PathBuf = fs.directory()
                        .join("segments");
  fs.write(&path, [0; 4])?;
  let owner: Arc<dyn StorageFile> = Arc::from(fs.open(&path, FileMode::Read)?);

  let database: Arc<Database> = Arc::new(Database::new(fs.directory(), fs.as_ref())?);
  let cache: Arc<SegmentCacheMirror> = Arc::new(SegmentCacheMirror::with_database(database.clone(), 4, fs.clone()));
  let mut outside: SegmentKey = key(0);
  outside.path = PathBuf::from("../segments");

  //
  //
  let error: Option<io::Error> = cache.get(&outside, 4, &owner)
                                      .await
                                      .err();
  //
  //

  let error: io::Error = error.unwrap();
  assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
  let detail: &db7_err::DbError = db7_err::find_db_error(&error).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::SegmentPathMustBeRelativeToTheDatabaseRoot);
  assert!(matches!(&detail.parameters()[0], db7_err::ErrorParameter::Path { name: "path", value } if value == &outside.path));
  assert_eq!(cache.bytes_in_use(), 0);
  assert_eq!(cache.database_root(), database.root());
  Ok(())
}
