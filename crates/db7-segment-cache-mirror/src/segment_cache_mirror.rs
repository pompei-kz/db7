//! Реализация Зеркала Кеширования Сегментов.
//!
//! Учитывает лимит памяти и обращения к сегментам, удерживает закреплённые слоты и записывает изменённые данные при сбросе или вытеснении.

use db7_err::p;

use std::{
  collections::HashMap,
  io,
  path::{Component, Path, PathBuf},
  sync::{Arc, Mutex, MutexGuard, Weak},
};

use async_lock::RwLock;
use event_listener::Event;

use db7_database::Database;
use db7_fs::{FileMode, FileSystem, StorageFile};

use crate::SegmentKey;

/// Содержимое сегмента и признак, что его изменения ещё нужно записать на диск.
#[rustfmt::skip]
struct SlotData {

  /// Полный буфер сегмента в памяти.
  bytes: Box<[u8]>,

  /// Признак изменений, ещё не записанных и не синхронизированных с диском.
  dirty: bool,
}

/// Загруженный сегмент. Связывает защищённый буфер с адресом обратной записи и открытой линией.
#[rustfmt::skip]
struct Slot {

  /// Логический адрес сегмента в кеше.
  key: SegmentKey,

  /// Слабая ссылка на файл метаданных, через который линия удерживает блокировку.
  owner: Weak<dyn StorageFile>,

  /// Данные сегмента и признак изменения под блокировкой чтения и записи.
  data: RwLock<SlotData>,
}

/// Состояние записи о сегменте в индексе кеша.
#[rustfmt::skip]
enum EntryState {

  /// Память зарезервирована, загрузка сегмента ещё не завершена.
  Loading,

  /// Сегмент загружен и доступен для закрепления.
  Ready(
    /// Общая ссылка на слот с загруженным сегментом.
    Arc<Slot>,
  ),

  /// Слот выбран для вытеснения. Операция удерживает его буфер до завершения записи.
  Evicting,
}

/// Запись индекса для сегмента. Учитывает состояние слота, память и обращения к нему.
#[rustfmt::skip]
struct Entry {

  /// Состояние загрузки, готовности или вытеснения слота.
  state: EntryState,

  /// Размер буфера или резерва под него в байтах.
  size: usize,

  /// Количество дескрипторов, удерживающих слот от вытеснения.
  pins: usize,

  /// Счётчик обращений с периодическим уменьшением веса давних обращений.
  uses: u64,

  /// Порядковый номер последнего обращения для выбора при равной частоте.
  last: u64,
}

/// Общее состояние кеша для поиска слотов, учёта памяти и выбора кандидатов на вытеснение.
#[derive(Default)]
#[rustfmt::skip]
struct Index {

  /// Таблица слотов и выполняющихся операций по логическим адресам сегментов.
  entries: HashMap<SegmentKey, Entry>,

  /// Суммарный размер буферов и резервов кеша в байтах.
  used: usize,

  /// Порядковый номер последнего обращения к кешу.
  sequence: u64,

  /// Следующий идентификатор открытия линии в кеше.
  next_line: u64,
}

impl Index {
  #[rustfmt::skip]
  fn record_access(&mut self, key: &SegmentKey) -> &mut Entry {

    self.sequence += 1;
    if self.sequence
           .is_multiple_of(1024)
    {
      for entry in self.entries.values_mut() {
        entry.uses /= 2;
      }
    }
    let entry: &mut Entry = self.entries
                                .get_mut(key)
                                .unwrap();
    entry.uses += 1;
    entry.last = self.sequence;
    entry
  }
}

/// Зеркало Кеширования Сегментов. Хранит сегменты в памяти, учитывает обращения
/// и записывает изменённые сегменты в файловую систему.
#[rustfmt::skip]
pub struct SegmentCacheMirror {

  /// Предельный суммарный размер буферов и резервов в байтах.
  segment_memory_limit_bytes: usize,

  /// Файловая система линий, обслуживаемых этим зеркалом.
  file_system: Arc<dyn FileSystem>,

  /// Общие параметры БД, в том числе корень для разрешения относительных ключей.
  database: Arc<Database>,

  /// Индекс слотов и учёт памяти под короткой блокировкой.
  index: Mutex<Index>,

  /// Событие изменения состояния, которое пробуждает ожидающие запросы.
  changed: Event,
}

impl SegmentCacheMirror {
  /// Создаёт зеркало с общими параметрами БД, лимитом памяти в байтах и файловой системой этой БД.
  #[rustfmt::skip]
  pub fn with_database(database: Arc<Database>, segment_memory_limit_bytes: usize, file_system: Arc<dyn FileSystem>) -> Self {

    Self { segment_memory_limit_bytes, file_system, database, index: Mutex::new(Index::default()), changed: Event::new() }
  }

  /// Возвращает общие параметры БД, с которыми создано зеркало.
  #[rustfmt::skip]
  pub fn database(&self) -> &Database {

    &self.database
  }

  /// Возвращает канонический путь к корневому каталогу БД.
  #[rustfmt::skip]
  pub fn database_root(&self) -> &Path {

    self.database
        .root()
  }

  /// Возвращает предел памяти для буферов сегментов в байтах.
  #[rustfmt::skip]
  pub fn segment_memory_limit_bytes(&self) -> usize {

    self.segment_memory_limit_bytes
  }

  /// Возвращает суммарный размер буферов сегментов в кеше и резервов под текущие загрузки в байтах.
  #[rustfmt::skip]
  pub fn bytes_in_use(&self) -> usize {

    self.index()
        .used
  }

  /// Возвращает файловую систему для открытия линий и их сегментов.
  #[rustfmt::skip]
  pub fn file_system(&self) -> &Arc<dyn FileSystem> {

    &self.file_system
  }

  #[rustfmt::skip]
  fn index(&self) -> MutexGuard<'_, Index> {

    self.index
        .lock()
        .expect("segment cache index poisoned")
  }

  /// Регистрирует одно открытие линии и возвращает его уникальный в этом кеше идентификатор.
  ///
  /// Вызывает панику при исчерпании пространства идентификаторов.
  #[rustfmt::skip]
  pub fn register_line(&self) -> u64 {

    let mut index: MutexGuard<'_, Index> = self.index();
    let key: u64 = index.next_line;
    index.next_line = key.checked_add(1)
                         .expect("segment cache key space exhausted");
    key
  }

  /// Удаляет из кеша готовые незакреплённые слоты линии без записи на диск.
  ///
  /// `line` — идентификатор, полученный от [`Self::register_line`]. Чтобы сохранить
  /// изменения, перед удалением вызовите [`Self::flush_line`].
  #[rustfmt::skip]
  pub fn discard_line(&self, line: u64) {

    let mut index: MutexGuard<'_, Index> = self.index();
    let mut discarded: usize = 0;
    index.entries
         .retain(|key: &SegmentKey, entry: &mut Entry| {
           if key.line == line && entry.pins == 0 && matches!(entry.state, EntryState::Ready(_)) {
             discarded += entry.size;
             false
           } else {
             true
           }
         });
    index.used -= discarded;
    drop(index);
    self.changed
        .notify(usize::MAX);
  }

  /// Возвращает закреплённый слот. При попадании учитывает обращение, при промахе
  /// резервирует память и загружает сегмент. Если место пока занято, ждёт его освобождения.
  ///
  /// - `key` задаёт открытие линии, путь к файлу и смещение сегмента в байтах.
  /// - `size` задаёт количество байтов, которые должны находиться в слоте.
  /// - `owner` — файл метаданных, удерживающий монопольную блокировку линии.
  ///
  /// Возвращает ошибку при некорректном относительном пути, превышении бюджета
  /// кеша или сбое чтения либо записи при вытеснении.
  #[rustfmt::skip]
  pub async fn get(self: &Arc<Self>, key: &SegmentKey, size: usize, owner: &Arc<dyn StorageFile>) -> io::Result<Pin> {

    if key.path
          .as_os_str()
          .is_empty()
       || !key.path
              .components()
              .all(|component: Component<'_>| matches!(component, Component::Normal(_)))
    {
      return Err(db7_err::with_parameter(db7_err::new(p!(hlKxzCQjU3),
                                                      db7_err::ErrorCode::SegmentPathMustBeRelativeToTheDatabaseRoot,
                                                      io::ErrorKind::InvalidInput,
                                                      "segment path must be relative to the database root"),
                                         db7_err::ErrorParameter::Path { name: "path",
                                                                         value: key.path
                                                                                   .clone() }));
    }
    if size > self.segment_memory_limit_bytes {
      return Err(db7_err::with_parameter(db7_err::with_parameter(db7_err::new(p!(XqgA83V9C4),
                                                                              db7_err::ErrorCode::SegmentExceedsCacheCapacity,
                                                                              io::ErrorKind::InvalidInput,
                                                                              "segment exceeds cache capacity"),
                                                                 db7_err::ErrorParameter::Unsigned { name: "segment_size",
                                                                                                     value: size as u64 }),
                                         db7_err::ErrorParameter::Unsigned { name: "cache_limit",
                                                                             value: self.segment_memory_limit_bytes as u64 }));
    }

    loop {
      let listener: event_listener::EventListener = self.changed
                                                        .listen();
      match self.request(key, size) {
        Request::Ready(slot) => return Ok(slot),
        Request::Load(operation) => {
          let owner: Arc<dyn StorageFile> = Arc::clone(owner);
          return db7_fs::complete_io("операция кэша сегментов", async move { operation.load(size, owner).await }).await;
        }
        Request::Evict(operation) => db7_fs::complete_io("операция кэша сегментов", async move { operation.evict().await }).await?,
        Request::Wait => listener.await,
      }
    }
  }

  #[rustfmt::skip]
  fn request(self: &Arc<Self>, key: &SegmentKey, size: usize) -> Request {

    let mut index: MutexGuard<'_, Index> = self.index();
    if index.entries
            .contains_key(key)
    {
      if !matches!(index.entries[key].state, EntryState::Ready(_)) {
        return Request::Wait;
      }
      return Request::Ready(self.pin(index.record_access(key)));
    }

    if size <= self.segment_memory_limit_bytes - index.used {
      index.used += size;
      index.entries
           .insert(key.clone(), Entry { state: EntryState::Loading, size, pins: 0, uses: 0, last: 0 });
      return Request::Load(Operation { cache: Arc::clone(self), key: key.clone(), original: None, finished: false });
    }

    let candidate: Option<SegmentKey> =
      index.entries
           .iter()
           .filter(|(_, entry): &(&SegmentKey, &Entry)| entry.pins == 0 && matches!(entry.state, EntryState::Ready(_)))
           .min_by_key(|(_, entry): &(&SegmentKey, &Entry)| (entry.uses, entry.last))
           .map(|(key, _): (&SegmentKey, &Entry)| key.clone());
    let Some(key): Option<SegmentKey> = candidate else {
      return Request::Wait;
    };
    let entry: &mut Entry = index.entries
                                 .get_mut(&key)
                                 .unwrap();
    let EntryState::Ready(slot): EntryState = std::mem::replace(&mut entry.state, EntryState::Evicting) else {
      unreachable!()
    };
    drop(index);
    Request::Evict(Operation { cache: Arc::clone(self), key, original: Some(slot), finished: false })
  }

  #[rustfmt::skip]
  fn pin(self: &Arc<Self>, entry: &mut Entry) -> Pin {

    let EntryState::Ready(slot): &EntryState = &entry.state else {
      unreachable!()
    };
    entry.pins += 1;
    Pin { cache: Arc::clone(self), slot: Some(Arc::clone(slot)) }
  }

  /// Дожидается операций кеша для указанной линии и записывает её изменённые слоты на диск.
  ///
  /// `line` — идентификатор, полученный от [`Self::register_line`]. При ошибке записи
  /// соответствующий слот сохраняет признак изменений для повторной попытки.
  #[rustfmt::skip]
  pub async fn flush_line(self: &Arc<Self>, line: u64) -> io::Result<()> {

    self.flush_slots(Some(line))
        .await
  }

  /// Дожидается текущих операций зеркала и синхронизирует изменённые сегменты всех линий.
  /// Для согласованного контрольного сброса вызывающая сторона останавливает изменения до завершения вызова.
  #[rustfmt::skip]
  pub async fn flush_all(self: &Arc<Self>) -> io::Result<()> {

    self.flush_slots(None)
        .await
  }

  #[rustfmt::skip]
  async fn flush_slots(self: &Arc<Self>, line: Option<u64>) -> io::Result<()> {

    loop {
      let listener: event_listener::EventListener = self.changed
                                                        .listen();
      if let Some(pins) = self.ready_slots(line) {
        for pin in pins {
          pin.flush()
             .await?;
        }
        return Ok(());
      }
      listener.await;
    }
  }

  #[rustfmt::skip]
  fn ready_slots(self: &Arc<Self>, line: Option<u64>) -> Option<Vec<Pin>> {

    let mut index: MutexGuard<'_, Index> = self.index();
    if index.entries
            .iter()
            .any(|(key, entry): (&SegmentKey, &Entry)| {
              line.is_none_or(|line: u64| key.line == line) && !matches!(entry.state, EntryState::Ready(_))
            })
    {
      return None;
    }
    Some(index.entries
              .iter_mut()
              .filter(|(key, _): &(&SegmentKey, &mut Entry)| line.is_none_or(|line: u64| key.line == line))
              .map(|(_, entry): (&SegmentKey, &mut Entry)| self.pin(entry))
              .collect())
  }
}

/// Следующий шаг обработки запроса к кешу.
#[rustfmt::skip]
enum Request {

  /// Сегмент доступен в памяти.
  Ready(
    /// Дескриптор закреплённого слота, который можно сразу вернуть.
    Pin,
  ),

  /// Для сегмента зарезервировано место, требуется чтение с диска.
  Load(
    /// Операция загрузки, отвечающая за запись в индекс и резерв памяти.
    Operation,
  ),

  /// Для продолжения запроса нужно освободить память.
  Evict(
    /// Операция вытеснения выбранного слота с записью изменений при необходимости.
    Operation,
  ),

  /// Нужно дождаться изменения состояния кеша и повторить поиск.
  Wait,
}

/// Незавершённая загрузка или вытеснение. При отмене освобождает резерв загрузки или возвращает вытесняемый слот в индекс.
#[rustfmt::skip]
struct Operation {

  /// Кеш, чей индекс обновляется после завершения операции.
  cache: Arc<SegmentCacheMirror>,

  /// Логический адрес загружаемого или вытесняемого сегмента.
  key: SegmentKey,

  /// Слот, который нужно восстановить в индексе, если вытеснение прервано.
  original: Option<Arc<Slot>>,

  /// Признак завершения операции, после которого `Drop` не восстанавливает индекс.
  finished: bool,
}

impl Operation {
  #[rustfmt::skip]
  async fn load(mut self, size: usize, owner: Arc<dyn StorageFile>) -> io::Result<Pin> {

    let path: PathBuf = self.cache
                            .database_root()
                            .join(&self.key
                                       .path);
    let file: Box<dyn StorageFile> = self.cache
                                         .file_system
                                         .open(&path, FileMode::Read)
                                         .await
                                         .map_err(|error: io::Error| {
                                           segment_io_error(p!(zt3UKfPGff),
                                                            error,
                                                            &path,
                                                            self.key
                                                                .offset,
                                                            size)
                                         })?;
    let bytes: Vec<u8> = file.read_exact_at(self.key.offset, vec![0; size]).await
                             .map_err(|error: io::Error| segment_io_error(p!(YgvqWCwCX7), error, &path, self.key.offset, size))?;
    let bytes: Box<[u8]> = bytes.into_boxed_slice();
    let slot: Arc<Slot> = Arc::new(Slot { key: self.key
                                                   .clone(),
                                          owner: Arc::downgrade(&owner),
                                          data: RwLock::new(SlotData { bytes, dirty: false }) });
    let pin: Pin = {
      let mut index: MutexGuard<'_, Index> = self.cache
                                                 .index();
      index.entries
           .get_mut(&self.key)
           .unwrap()
           .state = EntryState::Ready(slot);
      self.cache
          .pin(index.record_access(&self.key))
    };
    self.finished = true;
    self.cache
        .changed
        .notify(usize::MAX);
    Ok(pin)
  }

  #[rustfmt::skip]
  async fn evict(mut self) -> io::Result<()> {

    if let Some(slot) = &self.original {
      slot.write_back(&self.cache).await?;
    }
    self.original = None;
    self.remove_entry();
    self.finished = true;
    self.cache
        .changed
        .notify(usize::MAX);
    Ok(())
  }

  #[rustfmt::skip]
  fn remove_entry(&self) {

    let mut index: MutexGuard<'_, Index> = self.cache
                                               .index();
    let entry: Entry = index.entries
                            .remove(&self.key)
                            .unwrap();
    index.used -= entry.size;
  }
}

impl Drop for Operation {
  #[rustfmt::skip]
  fn drop(&mut self) {

    if self.finished {
      return;
    }
    if let Some(slot) = self.original
                            .take()
    {
      self.cache
          .index()
          .entries
          .get_mut(&self.key)
          .unwrap()
          .state = EntryState::Ready(slot);
    } else {
      self.remove_entry();
    }
    self.cache
        .changed
        .notify(usize::MAX);
  }
}

impl Slot {
  #[rustfmt::skip]
  async fn write_back(&self, cache: &SegmentCacheMirror) -> io::Result<()> {

    let Some(_lease): Option<Arc<dyn StorageFile>> = self.owner
                                                         .upgrade()
    else {
      return Ok(());
    };
    let mut data: async_lock::RwLockWriteGuard<'_, SlotData> = self.data
                                                                   .write()
                                                                   .await;
    if data.dirty {
      let path: PathBuf = cache.database_root()
                               .join(&self.key
                                          .path);
      let file: Box<dyn StorageFile> = cache.file_system
                                            .open(&path, FileMode::Write)
                                            .await
                                            .map_err(|error: io::Error| {
                                              segment_io_error(p!(vWHHTjxVyC),
                                                               error,
                                                               &path,
                                                               self.key
                                                                   .offset,
                                                               data.bytes
                                                                   .len())
                                            })?;
      file.write_all_at(self.key
                            .offset,
                        data.bytes.to_vec())
          .await
          .map_err(|error: io::Error| {
            segment_io_error(p!(iGHZrqMT1D),
                             error,
                             &path,
                             self.key
                                 .offset,
                             data.bytes
                                 .len())
          })?;
      file.sync_data()
          .await
          .map_err(|error: io::Error| {
            segment_io_error(p!(cMSMhbW8CJ),
                             error,
                             &path,
                             self.key
                                 .offset,
                             data.bytes
                                 .len())
          })?;
      data.dirty = false;
    }
    Ok(())
  }
}

#[rustfmt::skip]
fn segment_io_error(place_id: db7_err::PlaceId, error: io::Error, path: &Path, offset: u64, size: usize) -> io::Error {

  db7_err::with_parameters(db7_err::with_path(place_id, error, path),
                           [db7_err::ErrorParameter::Unsigned { name: "offset", value: offset },
                            db7_err::ErrorParameter::Unsigned { name: "size", value: size as u64 }])
}

/// Дескриптор доступа к сегменту. Удерживает слот в кеше до своего освобождения.
#[rustfmt::skip]
pub struct Pin {

  /// Кеш, из которого выдан дескриптор.
  cache: Arc<SegmentCacheMirror>,

  /// Закреплённый слот. При освобождении дескриптора ссылка извлекается перед снятием закрепления.
  slot: Option<Arc<Slot>>,
}

impl Pin {
  /// Вызывает `read` с байтами сегмента под блокировкой чтения и возвращает результат вызова.
  #[rustfmt::skip]
  pub async fn read<T>(&self, read: impl FnOnce(&[u8]) -> T) -> T {

    read(&self.slot
              .as_ref()
              .unwrap()
              .data
              .read()
              .await
              .bytes)
  }

  /// Помечает слот изменённым и вызывает `modify` с изменяемым буфером под блокировкой записи.
  /// Возвращает результат вызова. Запись на диск происходит при сбросе или вытеснении слота.
  #[rustfmt::skip]
  pub async fn modify<T>(&self, modify: impl FnOnce(&mut [u8]) -> T) -> T {

    let mut data: async_lock::RwLockWriteGuard<'_, SlotData> = self.slot
                                                                   .as_ref()
                                                                   .unwrap()
                                                                   .data
                                                                   .write()
                                                                   .await;
    data.dirty = true;
    modify(&mut data.bytes)
  }

  /// Записывает и синхронизирует изменённый сегмент, затем освобождает закрепление.
  /// Возвращает ошибку ввода-вывода. В этом случае слот сохраняет признак изменений.
  #[rustfmt::skip]
  pub async fn flush(self) -> io::Result<()> {

    db7_fs::complete_io("операция кэша сегментов", async move {
      self.slot.as_ref().unwrap().write_back(&self.cache).await
    }).await
  }
}

impl Drop for Pin {
  #[rustfmt::skip]
  fn drop(&mut self) {

    let mut index: MutexGuard<'_, Index> = self.cache
                                               .index();
    let slot: Arc<Slot> = self.slot
                              .take()
                              .unwrap();
    let entry: &mut Entry = index.entries
                                 .get_mut(&slot.key)
                                 .unwrap();
    drop(slot);
    entry.pins -= 1;
    drop(index);
    self.cache
        .changed
        .notify(usize::MAX);
  }
}

#[cfg(test)]
#[path = "segment_cache_mirror_aatst.rs"]
mod tests;
