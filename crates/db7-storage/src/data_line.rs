use std::{
  fs::{self, File, OpenOptions},
  io::{self, Read, Seek, SeekFrom, Write},
  marker::PhantomData,
  path::{Path, PathBuf},
  sync::Arc,
};

use async_lock::Mutex;

use crate::{
  Segment, SegmentCacheMirror, SegmentHeader, SegmentIndex, SegmentState,
  free_list::{self, SetState},
  segment::{
    self, HEADER_FIELDS, NO_SEGMENT, bad_input, decode_index, encode_index, index_width, invalid,
  },
  segment_cache::{Pin, SegmentKey},
};

const META_PREFIX_BYTES: usize = 13;
const HEAD_BYTES: usize = 8;

/// The common fields encoded in the first 13 bytes of a line's metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataLineMeta {
  pub struct_type: u16,
  pub segment_size_bytes: u32,
  pub segment_count_on_file: u32,
  pub data_byte_order: u8,
  pub segment_header_size_bytes: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct LineOptions {
  pub segment_size_bytes: u32,
  pub segment_count_on_file: u32,
}

impl Default for LineOptions {
  fn default() -> Self {
    Self {
      segment_size_bytes: 8192,
      segment_count_on_file: 131_072,
    }
  }
}

/// Type-specific information needed to locate segment files and free-list heads.
pub trait DataLineLayout: Send + Sync + 'static {
  type SegmentSet: Copy + Eq + Send + Sync + 'static;
  const STRUCT_TYPE: u16;
  const SEGMENT_HEADER_SIZE_BYTES: u16;
  /// Each set occupies one 8-byte free-list head in the stated order.
  const SEGMENT_SETS: &'static [Self::SegmentSet];
  /// Includes the final dot before the file index.
  fn file_prefix(id: u32, set: Self::SegmentSet) -> String;
}

/// An exclusively opened line. Call `flush` before dropping it to persist dirty segments.
pub struct DataLine<L: DataLineLayout> {
  directory: PathBuf,
  id: u32,
  meta: DataLineMeta,
  sets: Vec<SetState>,
  lease: Arc<File>,
  disk_gate: Arc<Mutex<()>>,
  cache: Arc<SegmentCacheMirror>,
  cache_line: u64,
  recovery_needed: bool,
  layout: PhantomData<L>,
}

impl DataLineMeta {
  fn encode(self) -> [u8; META_PREFIX_BYTES] {
    let mut bytes: [u8; META_PREFIX_BYTES] = [0; META_PREFIX_BYTES];
    bytes[..2].copy_from_slice(&self.struct_type.to_le_bytes());
    bytes[2..6].copy_from_slice(&self.segment_size_bytes.to_le_bytes());
    bytes[6..10].copy_from_slice(&self.segment_count_on_file.to_le_bytes());
    bytes[10] = self.data_byte_order;
    bytes[11..13].copy_from_slice(&self.segment_header_size_bytes.to_le_bytes());
    bytes
  }

  fn decode(bytes: [u8; META_PREFIX_BYTES]) -> Self {
    Self {
      struct_type: u16::from_le_bytes(bytes[..2].try_into().unwrap()),
      segment_size_bytes: u32::from_le_bytes(bytes[2..6].try_into().unwrap()),
      segment_count_on_file: u32::from_le_bytes(bytes[6..10].try_into().unwrap()),
      data_byte_order: bytes[10],
      segment_header_size_bytes: u16::from_le_bytes(bytes[11..].try_into().unwrap()),
    }
  }

  fn validate<L: DataLineLayout>(self, capacity: usize) -> io::Result<()> {
    let size: usize = self.segment_size_bytes as usize;
    let header: usize = usize::from(self.segment_header_size_bytes);
    if self.struct_type != L::STRUCT_TYPE
      || self.segment_header_size_bytes != L::SEGMENT_HEADER_SIZE_BYTES
      || !(1024..=1_048_576).contains(&size)
      || !size.is_power_of_two()
      || self.segment_count_on_file == 0
      || self.data_byte_order > 1
      || header < HEADER_FIELDS + index_width(size)
      || header >= size
    {
      return Err(invalid("invalid data line metadata"));
    }
    if size > capacity {
      return Err(bad_input("segment exceeds cache capacity"));
    }
    Ok(())
  }
}

impl<L: DataLineLayout> DataLine<L> {
  pub async fn create(
    directory: impl AsRef<Path>,
    id: u32,
    options: LineOptions,
    cache: Arc<SegmentCacheMirror>,
  ) -> io::Result<Self> {
    let directory: PathBuf = directory.as_ref().to_path_buf();
    let meta: DataLineMeta = DataLineMeta {
      struct_type: L::STRUCT_TYPE,
      segment_size_bytes: options.segment_size_bytes,
      segment_count_on_file: options.segment_count_on_file,
      data_byte_order: u8::from(cfg!(target_endian = "big")),
      segment_header_size_bytes: L::SEGMENT_HEADER_SIZE_BYTES,
    };
    meta.validate::<L>(cache.capacity_bytes())?;
    let (directory, lease): (PathBuf, File) = blocking::unblock(move || {
      let directory: PathBuf = fs::canonicalize(directory)?;
      validate_layout::<L>(id)?;
      for &set in L::SEGMENT_SETS {
        if !free_list::file_indices(&directory, &L::file_prefix(id, set))?.is_empty() {
          return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "segment files already exist",
          ));
        }
      }
      let mut file: File = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(directory.join(format!("{id}.meta")))?;
      file.try_lock().map_err(io::Error::from)?;
      file.write_all(&meta.encode())?;
      for _ in L::SEGMENT_SETS {
        file.write_all(&NO_SEGMENT.to_le_bytes())?;
      }
      file.sync_all()?;
      sync_directory(&directory)?;
      Ok::<_, io::Error>((directory, file))
    })
    .await?;
    Ok(Self::new(directory, id, meta, lease, cache))
  }

  pub async fn open(
    directory: impl AsRef<Path>,
    id: u32,
    cache: Arc<SegmentCacheMirror>,
  ) -> io::Result<Self> {
    let directory: PathBuf = directory.as_ref().to_path_buf();
    let (directory, lease, meta): (PathBuf, File, DataLineMeta) = blocking::unblock(move || {
      let directory: PathBuf = fs::canonicalize(directory)?;
      validate_layout::<L>(id)?;
      let mut file: File = OpenOptions::new()
        .read(true)
        .write(true)
        .open(directory.join(format!("{id}.meta")))?;
      file.try_lock().map_err(io::Error::from)?;
      let expected: u64 = (META_PREFIX_BYTES + HEAD_BYTES * L::SEGMENT_SETS.len()) as u64;
      if file.metadata()?.len() != expected {
        return Err(invalid("invalid data line metadata length"));
      }
      let mut bytes: [u8; META_PREFIX_BYTES] = [0; META_PREFIX_BYTES];
      file.read_exact(&mut bytes)?;
      Ok::<_, io::Error>((directory, file, DataLineMeta::decode(bytes)))
    })
    .await?;
    meta.validate::<L>(cache.capacity_bytes())?;
    let mut line: Self = Self::new(directory, id, meta, lease, cache);
    line.recover().await?;
    Ok(line)
  }

  fn new(
    directory: PathBuf,
    id: u32,
    meta: DataLineMeta,
    lease: File,
    cache: Arc<SegmentCacheMirror>,
  ) -> Self {
    let cache_line: u64 = cache.register_line();
    Self {
      directory,
      id,
      meta,
      sets: vec![SetState::default(); L::SEGMENT_SETS.len()],
      lease: Arc::new(lease),
      disk_gate: Arc::new(Mutex::new(())),
      cache,
      cache_line,
      recovery_needed: false,
      layout: PhantomData,
    }
  }

  pub fn metadata(&self) -> DataLineMeta {
    self.meta
  }

  pub fn structure_path(&self) -> PathBuf {
    self.directory.join(format!("{}.struct", self.id))
  }

  pub fn segment_count(&self, set: L::SegmentSet) -> io::Result<u64> {
    self.ensure_ready()?;
    Ok(self.sets[self.set_position(set)?].count)
  }

  pub fn free_head(&self, set: L::SegmentSet) -> io::Result<Option<SegmentIndex>> {
    self.ensure_ready()?;
    Ok(self.sets[self.set_position(set)?].head)
  }

  pub async fn read_segment<T>(
    &self,
    set: L::SegmentSet,
    index: SegmentIndex,
    read: impl FnOnce(Segment<'_>) -> T,
  ) -> io::Result<T> {
    self.ensure_ready()?;
    let position: usize = self.set_position(set)?;
    let pin: Pin = self.pin(position, index).await?;
    pin
      .read(|bytes| Segment::decode(bytes, self.header_size()).map(read))
      .await
  }

  /// Replace the packed tuples of an allocated segment in the cache.
  pub async fn write_tuples(
    &mut self,
    set: L::SegmentSet,
    index: SegmentIndex,
    tuples: &[&[u8]],
  ) -> io::Result<()> {
    self.recover_if_needed().await?;
    let position: usize = self.set_position(set)?;
    let header_size: usize = self.header_size();
    segment::check_tuples(self.segment_size(), header_size, tuples)?;
    let pin: Pin = self.pin(position, index).await?;
    pin
      .read(|bytes| Segment::decode(bytes, header_size).map(|_| ()))
      .await?;
    pin
      .modify(|bytes| segment::write_tuples(bytes, header_size, tuples))
      .await;
    Ok(())
  }

  pub async fn allocate_segment(&mut self, set: L::SegmentSet) -> io::Result<SegmentIndex> {
    self.recover_if_needed().await?;
    let position: usize = self.set_position(set)?;
    let allocated: SegmentHeader = SegmentHeader {
      state: SegmentState::Allocated,
      tuple_count: 0,
    };
    if let Some(index) = self.sets[position].head {
      let pin: Pin = self.pin(position, index).await?;
      let SegmentState::Free { next_free_segment }: SegmentState = self.header(&pin).await?.state
      else {
        return Err(invalid("free list points to an allocated segment"));
      };
      self.recovery_needed = true;
      self.write_header(pin, allocated).await?;
      self.publish_head(position, next_free_segment).await?;
      self.recovery_needed = false;
      return Ok(index);
    }

    let index: SegmentIndex = SegmentIndex(self.sets[position].count);
    if index.0 == NO_SEGMENT {
      return Err(bad_input("segment index exhausted"));
    }
    let key: SegmentKey = self.key(position, index);
    let size: usize = self.segment_size();
    let mut header: Vec<u8> = vec![0; self.header_size()];
    allocated.write(&mut header, index_width(size));
    self.recovery_needed = true;
    self
      .disk(move |_| {
        let mut file: File = OpenOptions::new()
          .write(true)
          .create(true)
          .truncate(false)
          .open(&key.path)?;
        if file.metadata()?.len() != key.offset {
          return Err(invalid("unexpected segment file length before extension"));
        }
        let end: u64 = key
          .offset
          .checked_add(size as u64)
          .ok_or_else(|| invalid("file length overflow"))?;
        file.seek(SeekFrom::Start(key.offset))?;
        file.write_all(&header)?;
        file.set_len(end)?;
        file.sync_all()?;
        if key.offset == 0 {
          sync_directory(key.path.parent().expect("segment file parent"))?;
        }
        Ok(())
      })
      .await?;
    self.sets[position].count += 1;
    self.recovery_needed = false;
    Ok(index)
  }

  /// Return an empty segment. The caller must already have removed its live references.
  pub async fn release_segment(
    &mut self,
    set: L::SegmentSet,
    index: SegmentIndex,
  ) -> io::Result<()> {
    self.recover_if_needed().await?;
    let position: usize = self.set_position(set)?;
    let pin: Pin = self.pin(position, index).await?;
    let header: SegmentHeader = self.header(&pin).await?;
    if header.state != SegmentState::Allocated || header.tuple_count != 0 {
      return Err(bad_input("only an allocated empty segment can be released"));
    }
    let free: SegmentHeader = SegmentHeader {
      state: SegmentState::Free {
        next_free_segment: self.sets[position].head,
      },
      tuple_count: 0,
    };
    self.recovery_needed = true;
    self.write_header(pin, free).await?;
    self.publish_head(position, Some(index)).await?;
    self.recovery_needed = false;
    Ok(())
  }

  pub async fn flush(&mut self) -> io::Result<()> {
    self.recover_if_needed().await?;
    self.cache.flush_line(self.cache_line).await
  }

  pub async fn recover(&mut self) -> io::Result<()> {
    self.recovery_needed = true;
    self.cache.flush_line(self.cache_line).await?;
    let directory: PathBuf = self.directory.clone();
    let id: u32 = self.id;
    let meta: DataLineMeta = self.meta;
    let sets: Vec<SetState> = self
      .disk(move |file| {
        let mut sets: Vec<SetState> = Vec::with_capacity(L::SEGMENT_SETS.len());
        for (position, &set) in L::SEGMENT_SETS.iter().enumerate() {
          let mut bytes: [u8; HEAD_BYTES] = [0; HEAD_BYTES];
          file.seek(SeekFrom::Start(head_offset(position)))?;
          file.read_exact(&mut bytes)?;
          let head: Option<SegmentIndex> = decode_index(u64::from_le_bytes(bytes));
          let state: SetState = free_list::scan(&directory, &L::file_prefix(id, set), meta, head)?;
          if state.head != head {
            write_head(file, position, state.head)?;
          }
          sets.push(state);
        }
        Ok(sets)
      })
      .await?;
    self.sets = sets;
    self.recovery_needed = false;
    Ok(())
  }

  fn ensure_ready(&self) -> io::Result<()> {
    if self.recovery_needed {
      return Err(io::Error::other(
        "data line requires recovery after an interrupted update",
      ));
    }
    Ok(())
  }

  async fn recover_if_needed(&mut self) -> io::Result<()> {
    if self.recovery_needed {
      self.recover().await?;
    }
    Ok(())
  }

  fn set_position(&self, set: L::SegmentSet) -> io::Result<usize> {
    L::SEGMENT_SETS
      .iter()
      .position(|&entry| entry == set)
      .ok_or_else(|| bad_input("unknown segment set"))
  }

  fn segment_size(&self) -> usize {
    self.meta.segment_size_bytes as usize
  }

  fn header_size(&self) -> usize {
    usize::from(self.meta.segment_header_size_bytes)
  }

  fn key(&self, position: usize, index: SegmentIndex) -> SegmentKey {
    let per_file: u64 = u64::from(self.meta.segment_count_on_file);
    let prefix: String = L::file_prefix(self.id, L::SEGMENT_SETS[position]);
    SegmentKey {
      line: self.cache_line,
      path: self
        .directory
        .join(format!("{prefix}{}", index.0 / per_file)),
      offset: (index.0 % per_file) * u64::from(self.meta.segment_size_bytes),
    }
  }

  async fn pin(&self, position: usize, index: SegmentIndex) -> io::Result<Pin> {
    if index.0 >= self.sets[position].count {
      return Err(bad_input("segment index out of range"));
    }
    self
      .cache
      .get(&self.key(position, index), self.segment_size(), &self.lease)
      .await
  }

  async fn header(&self, pin: &Pin) -> io::Result<SegmentHeader> {
    pin
      .read(|bytes| SegmentHeader::decode(&bytes[..self.header_size()], index_width(bytes.len())))
      .await
  }

  async fn write_header(&self, pin: Pin, header: SegmentHeader) -> io::Result<()> {
    pin
      .modify(|bytes| {
        let width: usize = index_width(bytes.len());
        header.write(&mut bytes[..self.header_size()], width);
      })
      .await;
    pin.flush().await
  }

  async fn publish_head(&mut self, position: usize, head: Option<SegmentIndex>) -> io::Result<()> {
    self
      .disk(move |file| write_head(file, position, head))
      .await?;
    self.sets[position].head = head;
    Ok(())
  }

  async fn disk<T: Send + 'static>(
    &self,
    operation: impl FnOnce(&mut &File) -> io::Result<T> + Send + 'static,
  ) -> io::Result<T> {
    let lease: Arc<File> = Arc::clone(&self.lease);
    let guard: async_lock::MutexGuardArc<()> = self.disk_gate.lock_arc().await;
    blocking::unblock(move || {
      let _guard: async_lock::MutexGuardArc<()> = guard;
      operation(&mut &*lease)
    })
    .await
  }
}

impl<L: DataLineLayout> Drop for DataLine<L> {
  fn drop(&mut self) {
    self.cache.discard_line(self.cache_line);
  }
}

fn head_offset(position: usize) -> u64 {
  (META_PREFIX_BYTES + position * HEAD_BYTES) as u64
}

fn write_head(file: &mut &File, position: usize, head: Option<SegmentIndex>) -> io::Result<()> {
  file.seek(SeekFrom::Start(head_offset(position)))?;
  file.write_all(&encode_index(head).to_le_bytes())?;
  file.sync_data()
}

fn validate_layout<L: DataLineLayout>(id: u32) -> io::Result<()> {
  let mut prefixes: Vec<String> = Vec::new();
  for &set in L::SEGMENT_SETS {
    let prefix: String = L::file_prefix(id, set);
    if !prefix.starts_with(&format!("{id}."))
      || !prefix.ends_with('.')
      || !prefix
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-')
      || prefixes.contains(&prefix)
    {
      return Err(bad_input("invalid or duplicate segment file prefix"));
    }
    prefixes.push(prefix);
  }
  Ok(())
}

fn sync_directory(directory: &Path) -> io::Result<()> {
  #[cfg(unix)]
  File::open(directory)?.sync_all()?;
  #[cfg(not(unix))]
  let _ = directory;
  Ok(())
}

#[cfg(test)]
#[path = "data_line_aatst.rs"]
mod tests;
