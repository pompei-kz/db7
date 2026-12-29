//! Внутренние блокирующие примитивы резервного и тестового файловых механизмов.
//!
//! Используются только реализациями файлового слоя, а не потребителями БД.

use std::{
  ffi::OsString,
  io,
  path::{Path, PathBuf},
};

use crate::FileMode;

/// Открытый файл хранилища. Смещения измеряются в байтах от начала файла.
#[rustfmt::skip]
pub(crate) trait SyncStorageFile: Send + Sync {

  /// Возвращает размер файла в байтах.
  fn size_bytes(&self) -> io::Result<u64>;

  /// Меняет размер файла. При расширении новые байты читаются как нули.
  fn set_len(&self, len: u64) -> io::Result<()>;

  /// Заполняет весь буфер с заданного смещения. Если байтов недостаточно, возвращает ошибку.
  fn read_exact_at(&self, offset: u64, bytes: &mut [u8]) -> io::Result<()>;

  /// Записывает весь буфер с заданного смещения, расширяя файл при необходимости.
  fn write_all_at(&self, offset: u64, bytes: &[u8]) -> io::Result<()>;

  /// Синхронизирует содержимое файла.
  fn sync_data(&self) -> io::Result<()>;

  /// Синхронизирует содержимое и метаданные файла.
  fn sync_all(&self) -> io::Result<()>;

  /// Пытается монопольно заблокировать файл без ожидания. Блокировка действует до закрытия дескриптора.
  fn try_lock(&self) -> io::Result<()>;
}

/// Синхронные файловые операции, используемые хранилищем. Асинхронный код выполняет их в пуле блокирующих операций.
#[rustfmt::skip]
pub(crate) trait SyncFileSystem: Send + Sync {

  /// Возвращает канонический путь к существующему каталогу.
  fn canonicalize_directory(&self, path: &Path) -> io::Result<PathBuf>;

  /// Возвращает имена непосредственных записей каталога.
  fn read_dir_names(&self, directory: &Path) -> io::Result<Vec<OsString>>;

  /// Открывает файл в выбранном режиме.
  fn open(&self, path: &Path, mode: FileMode) -> io::Result<Box<dyn SyncStorageFile>>;

  /// Синхронизирует записи каталога на платформах, где это поддерживается.
  fn sync_directory(&self, directory: &Path) -> io::Result<()>;
}
