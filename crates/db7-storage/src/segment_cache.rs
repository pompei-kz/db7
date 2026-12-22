use std::{
  collections::HashMap,
  fs::{File, OpenOptions},
  io::{self, Read, Seek, SeekFrom, Write},
  path::PathBuf,
  sync::{Arc, Mutex, MutexGuard, Weak},
};

use async_lock::RwLock;
use event_listener::Event;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SegmentKey {
  pub(crate) line: u64,
  pub(crate) path: PathBuf,
  pub(crate) offset: u64,
}

struct SlotData {
  bytes: Box<[u8]>,
  dirty: bool,
}

struct Slot {
  key: SegmentKey,
  owner: Weak<File>,
  data: RwLock<SlotData>,
}

enum EntryState {
  Loading,
  Ready(Arc<Slot>),
  Evicting,
}

struct Entry {
  state: EntryState,
  size: usize,
  pins: usize,
  uses: u64,
  last: u64,
}

#[derive(Default)]
struct Index {
  entries: HashMap<SegmentKey, Entry>,
  used: usize,
  sequence: u64,
  next_line: u64,
}

impl Index {
  fn record_access(&mut self, key: &SegmentKey) -> &mut Entry {
    self.sequence += 1;
    if self.sequence.is_multiple_of(1024) {
      for entry in self.entries.values_mut() {
        entry.uses /= 2;
      }
    }
    let entry: &mut Entry = self.entries.get_mut(key).unwrap();
    entry.uses += 1;
    entry.last = self.sequence;
    entry
  }
}

/// Shared, byte-bounded cache of opened lines' segments.
pub struct SegmentCacheMirror {
  capacity: usize,
  index: Mutex<Index>,
  changed: Event,
}

impl SegmentCacheMirror {
  pub fn new(capacity_bytes: usize) -> Self {
    Self {
      capacity: capacity_bytes,
      index: Mutex::new(Index::default()),
      changed: Event::new(),
    }
  }

  pub fn capacity_bytes(&self) -> usize {
    self.capacity
  }

  pub fn bytes_in_use(&self) -> usize {
    self.index().used
  }

  fn index(&self) -> MutexGuard<'_, Index> {
    self.index.lock().expect("segment cache index poisoned")
  }

  pub(crate) fn register_line(&self) -> u64 {
    let mut index: MutexGuard<'_, Index> = self.index();
    let key: u64 = index.next_line;
    index.next_line = key
      .checked_add(1)
      .expect("segment cache key space exhausted");
    key
  }

  pub(crate) fn discard_line(&self, line: u64) {
    let mut index: MutexGuard<'_, Index> = self.index();
    let mut discarded: usize = 0;
    index.entries.retain(|key, entry| {
      if key.line == line && entry.pins == 0 && matches!(entry.state, EntryState::Ready(_)) {
        discarded += entry.size;
        false
      } else {
        true
      }
    });
    index.used -= discarded;
    drop(index);
    self.changed.notify(usize::MAX);
  }

  pub(crate) async fn get(
    self: &Arc<Self>,
    key: &SegmentKey,
    size: usize,
    owner: &Arc<File>,
  ) -> io::Result<Pin> {
    if size > self.capacity {
      return Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "segment exceeds cache capacity",
      ));
    }

    loop {
      let listener: event_listener::EventListener = self.changed.listen();
      match self.request(key, size) {
        Request::Ready(slot) => return Ok(slot),
        Request::Load(operation) => {
          let owner: Arc<File> = Arc::clone(owner);
          return blocking::unblock(move || operation.load(size, owner)).await;
        }
        Request::Evict(operation) => blocking::unblock(move || operation.evict()).await?,
        Request::Wait => listener.await,
      }
    }
  }

  fn request(self: &Arc<Self>, key: &SegmentKey, size: usize) -> Request {
    let mut index: MutexGuard<'_, Index> = self.index();
    if index.entries.contains_key(key) {
      if !matches!(index.entries[key].state, EntryState::Ready(_)) {
        return Request::Wait;
      }
      return Request::Ready(self.pin(index.record_access(key)));
    }

    if size <= self.capacity - index.used {
      index.used += size;
      index.entries.insert(
        key.clone(),
        Entry {
          state: EntryState::Loading,
          size,
          pins: 0,
          uses: 0,
          last: 0,
        },
      );
      return Request::Load(Operation {
        cache: Arc::clone(self),
        key: key.clone(),
        original: None,
        finished: false,
      });
    }

    let candidate: Option<SegmentKey> = index
      .entries
      .iter()
      .filter(|(_, entry)| entry.pins == 0 && matches!(entry.state, EntryState::Ready(_)))
      .min_by_key(|(_, entry)| (entry.uses, entry.last))
      .map(|(key, _)| key.clone());
    let Some(key): Option<SegmentKey> = candidate else {
      return Request::Wait;
    };
    let entry: &mut Entry = index.entries.get_mut(&key).unwrap();
    let EntryState::Ready(slot): EntryState =
      std::mem::replace(&mut entry.state, EntryState::Evicting)
    else {
      unreachable!()
    };
    drop(index);
    Request::Evict(Operation {
      cache: Arc::clone(self),
      key,
      original: Some(slot),
      finished: false,
    })
  }

  fn pin(self: &Arc<Self>, entry: &mut Entry) -> Pin {
    let EntryState::Ready(slot): &EntryState = &entry.state else {
      unreachable!()
    };
    entry.pins += 1;
    Pin {
      cache: Arc::clone(self),
      slot: Some(Arc::clone(slot)),
    }
  }

  pub(crate) async fn flush_line(self: &Arc<Self>, line: u64) -> io::Result<()> {
    loop {
      let listener: event_listener::EventListener = self.changed.listen();
      if let Some(pins) = self.ready_line(line) {
        for pin in pins {
          pin.flush().await?;
        }
        return Ok(());
      }
      listener.await;
    }
  }

  fn ready_line(self: &Arc<Self>, line: u64) -> Option<Vec<Pin>> {
    let mut index: MutexGuard<'_, Index> = self.index();
    if index
      .entries
      .iter()
      .any(|(key, entry)| key.line == line && !matches!(entry.state, EntryState::Ready(_)))
    {
      return None;
    }
    Some(
      index
        .entries
        .iter_mut()
        .filter(|(key, _)| key.line == line)
        .map(|(_, entry)| self.pin(entry))
        .collect(),
    )
  }
}

enum Request {
  Ready(Pin),
  Load(Operation),
  Evict(Operation),
  Wait,
}

struct Operation {
  cache: Arc<SegmentCacheMirror>,
  key: SegmentKey,
  original: Option<Arc<Slot>>,
  finished: bool,
}

impl Operation {
  fn load(mut self, size: usize, owner: Arc<File>) -> io::Result<Pin> {
    let mut file: File = File::open(&self.key.path)?;
    file.seek(SeekFrom::Start(self.key.offset))?;
    let mut bytes: Box<[u8]> = vec![0; size].into_boxed_slice();
    file.read_exact(&mut bytes)?;
    let slot: Arc<Slot> = Arc::new(Slot {
      key: self.key.clone(),
      owner: Arc::downgrade(&owner),
      data: RwLock::new(SlotData {
        bytes,
        dirty: false,
      }),
    });
    let pin: Pin = {
      let mut index: MutexGuard<'_, Index> = self.cache.index();
      index.entries.get_mut(&self.key).unwrap().state = EntryState::Ready(slot);
      self.cache.pin(index.record_access(&self.key))
    };
    self.finished = true;
    self.cache.changed.notify(usize::MAX);
    Ok(pin)
  }

  fn evict(mut self) -> io::Result<()> {
    if let Some(slot) = &self.original {
      slot.write_back()?;
    }
    self.original = None;
    self.remove_entry();
    self.finished = true;
    self.cache.changed.notify(usize::MAX);
    Ok(())
  }

  fn remove_entry(&self) {
    let mut index: MutexGuard<'_, Index> = self.cache.index();
    let entry: Entry = index.entries.remove(&self.key).unwrap();
    index.used -= entry.size;
  }
}

impl Drop for Operation {
  fn drop(&mut self) {
    if self.finished {
      return;
    }
    if let Some(slot) = self.original.take() {
      self.cache.index().entries.get_mut(&self.key).unwrap().state = EntryState::Ready(slot);
    } else {
      self.remove_entry();
    }
    self.cache.changed.notify(usize::MAX);
  }
}

impl Slot {
  fn write_back(&self) -> io::Result<()> {
    let Some(_lease): Option<Arc<File>> = self.owner.upgrade() else {
      return Ok(());
    };
    let mut data: async_lock::RwLockWriteGuard<'_, SlotData> = self.data.write_blocking();
    if data.dirty {
      let mut file: File = OpenOptions::new().write(true).open(&self.key.path)?;
      file.seek(SeekFrom::Start(self.key.offset))?;
      file.write_all(&data.bytes)?;
      file.sync_data()?;
      data.dirty = false;
    }
    Ok(())
  }
}

pub(crate) struct Pin {
  cache: Arc<SegmentCacheMirror>,
  slot: Option<Arc<Slot>>,
}

impl Pin {
  pub(crate) async fn read<T>(&self, read: impl FnOnce(&[u8]) -> T) -> T {
    read(&self.slot.as_ref().unwrap().data.read().await.bytes)
  }

  pub(crate) async fn modify<T>(&self, modify: impl FnOnce(&mut [u8]) -> T) -> T {
    let mut data: async_lock::RwLockWriteGuard<'_, SlotData> =
      self.slot.as_ref().unwrap().data.write().await;
    data.dirty = true;
    modify(&mut data.bytes)
  }

  pub(crate) async fn flush(self) -> io::Result<()> {
    blocking::unblock(move || self.slot.as_ref().unwrap().write_back()).await
  }
}

impl Drop for Pin {
  fn drop(&mut self) {
    let mut index: MutexGuard<'_, Index> = self.cache.index();
    let slot: Arc<Slot> = self.slot.take().unwrap();
    let entry: &mut Entry = index.entries.get_mut(&slot.key).unwrap();
    drop(slot);
    entry.pins -= 1;
    drop(index);
    self.cache.changed.notify(usize::MAX);
  }
}

#[cfg(test)]
#[path = "segment_cache_aatst.rs"]
mod tests;
