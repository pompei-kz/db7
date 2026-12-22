use std::{
  io,
  path::{Path, PathBuf},
  sync::Arc,
};

use crate::{DataLine, DataLineLayout, LineOptions, Segment, SegmentCacheMirror, SegmentIndex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicalTableSegmentSet {
  Data,
  Appendix,
}

#[derive(Clone, Copy, Debug)]
pub struct PhysicalTableLayout;

impl DataLineLayout for PhysicalTableLayout {
  type SegmentSet = PhysicalTableSegmentSet;

  const STRUCT_TYPE: u16 = 1;
  const SEGMENT_HEADER_SIZE_BYTES: u16 = 12;
  const SEGMENT_SETS: &'static [PhysicalTableSegmentSet] = &[
    PhysicalTableSegmentSet::Data,
    PhysicalTableSegmentSet::Appendix,
  ];

  fn file_prefix(id: u32, set: Self::SegmentSet) -> String {
    match set {
      PhysicalTableSegmentSet::Data => format!("{id}."),
      PhysicalTableSegmentSet::Appendix => format!("{id}.appendix."),
    }
  }
}

/// Storage for a physical table's data and appendix segments.
pub struct PhysicalTable {
  line: DataLine<PhysicalTableLayout>,
}

impl PhysicalTable {
  pub async fn create(
    directory: impl AsRef<Path>,
    id: u32,
    options: LineOptions,
    cache: Arc<SegmentCacheMirror>,
  ) -> io::Result<Self> {
    Ok(Self {
      line: DataLine::create(directory, id, options, cache).await?,
    })
  }

  pub async fn open(
    directory: impl AsRef<Path>,
    id: u32,
    cache: Arc<SegmentCacheMirror>,
  ) -> io::Result<Self> {
    Ok(Self {
      line: DataLine::open(directory, id, cache).await?,
    })
  }

  pub fn line(&self) -> &DataLine<PhysicalTableLayout> {
    &self.line
  }

  pub fn structure_path(&self) -> PathBuf {
    self.line.structure_path()
  }

  pub async fn allocate_segment(
    &mut self,
    set: PhysicalTableSegmentSet,
  ) -> io::Result<SegmentIndex> {
    self.line.allocate_segment(set).await
  }

  pub async fn read_segment<T>(
    &self,
    set: PhysicalTableSegmentSet,
    index: SegmentIndex,
    read: impl FnOnce(Segment<'_>) -> T,
  ) -> io::Result<T> {
    self.line.read_segment(set, index, read).await
  }

  pub async fn write_tuples(
    &mut self,
    set: PhysicalTableSegmentSet,
    index: SegmentIndex,
    tuples: &[&[u8]],
  ) -> io::Result<()> {
    self.line.write_tuples(set, index, tuples).await
  }

  pub async fn release_segment(
    &mut self,
    set: PhysicalTableSegmentSet,
    index: SegmentIndex,
  ) -> io::Result<()> {
    self.line.release_segment(set, index).await
  }

  pub async fn flush(&mut self) -> io::Result<()> {
    self.line.flush().await
  }
}
