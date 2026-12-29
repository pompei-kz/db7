//! Асинхронный файловый доступ Windows с позиционными операциями через IOCP.
//!
//! Остальные файловые и каталожные операции выполняются в пуле блокирующих задач.

use std::{
  ffi::OsString,
  fs::{File, OpenOptions},
  io,
  path::{Path, PathBuf},
  sync::Arc,
};

use db7_err::p;
use std::os::windows::fs::OpenOptionsExt;
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OVERLAPPED;

use crate::{FileFuture, FileMode, FileSystem, OsFallbackFileSystem, StorageFile, windows_iocp::WindowsIocp};

/// Файловая система Windows с драйвером IOCP.
#[rustfmt::skip]
pub struct WindowsFileSystem {

  /// Очередь позиционного ввода-вывода.
  driver: Arc<WindowsIocp>,

}

impl WindowsAsyncFile {
  #[rustfmt::skip]
  fn lock_gate(&self) -> FileFuture<'_, async_lock::MutexGuardArc<()>> {

    let gate: Arc<async_lock::Mutex<()>> = self.gate.clone();
    let driver: Arc<WindowsIocp> = self.driver.clone();
    let path: PathBuf = self.path.clone();
    Box::pin(async move {
      let guard: Option<async_lock::MutexGuardArc<()>> = futures_lite::future::or(
        async { Some(gate.lock_arc().await) },
        async { driver.closed().await; None },
      ).await;

      match guard {
        Some(guard) if !driver.is_closed() => Ok(guard),
        _ => Err(db7_err::with_parameters(db7_err::other(p!(vY6A3mL9Rx), db7_err::ErrorCode::FileIoDriverStopped, "IOCP driver stopped"), [db7_err::ErrorParameter::Text { name: "operation", value: "ожидание файловой операции".into() }, db7_err::ErrorParameter::Path { name: "path", value: path }])),
      }
    })
  }

  #[rustfmt::skip]
  fn schedule<T: Send + 'static>(&self, operation: impl FnOnce(Arc<File>) -> io::Result<T> + Send + 'static) -> FileFuture<'_, T> {

    let file: Arc<File> = self.file.clone();
    Box::pin(async move {
      let guard: async_lock::MutexGuardArc<()> = self.lock_gate().await?;
      blocking::unblock(move || {
        let _guard: async_lock::MutexGuardArc<()> = guard;
        operation(file)
      }).await
    })
  }
}

/// Открытый файл Windows, разделяемый с работающими операциями.
#[rustfmt::skip]
struct WindowsAsyncFile {

  /// Дескриптор файла.
  file: Arc<File>,

  /// Путь для диагностики.
  path: PathBuf,

  /// Очередь позиционного ввода-вывода.
  driver: Arc<WindowsIocp>,

  /// Блокировка порядка операций одного дескриптора.
  gate: Arc<async_lock::Mutex<()>>,
}

impl WindowsFileSystem {
  /// Создаёт драйвер; при недоступности IOCP возвращает причину ошибки ОС.
  #[rustfmt::skip]
  pub fn new() -> io::Result<Self> {

    Ok(Self { driver: Arc::new(WindowsIocp::new().map_err(|error: io::Error| db7_err::with_operation(p!(kKrwddubQq), error, "инициализация IOCP"))?) })
  }
}

impl FileSystem for WindowsFileSystem {
  #[rustfmt::skip]
  fn canonicalize_directory<'a>(&'a self, path: &'a Path) -> FileFuture<'a, PathBuf> {

    OsFallbackFileSystem.canonicalize_directory(path)
  }

  #[rustfmt::skip]
  fn read_dir_names<'a>(&'a self, directory: &'a Path) -> FileFuture<'a, Vec<OsString>> {

    OsFallbackFileSystem.read_dir_names(directory)
  }

  #[rustfmt::skip]
  fn sync_directory<'a>(&'a self, directory: &'a Path) -> FileFuture<'a, ()> {

    OsFallbackFileSystem.sync_directory(directory)
  }

  #[rustfmt::skip]
  fn open<'a>(&'a self, path: &'a Path, mode: FileMode) -> FileFuture<'a, Box<dyn StorageFile>> {

    let path: PathBuf = path.to_path_buf();
    let driver: Arc<WindowsIocp> = self.driver.clone();
    Box::pin(async move {
      let open_path: PathBuf = path.clone();
      let file: File = blocking::unblock(move || {
        let mut options: OpenOptions = OpenOptions::new();
        options.custom_flags(FILE_FLAG_OVERLAPPED);
        match mode {
          FileMode::Read => options.read(true),
          FileMode::Write => options.write(true),
          FileMode::ReadWrite => options.read(true).write(true),
          FileMode::CreateIfMissing => options.write(true).create(true),
          FileMode::CreateNew => options.read(true).write(true).create_new(true),
        };
        options.open(&open_path).map_err(|error: io::Error| db7_err::with_path(p!(L4Qyf8D2AQ), error, &open_path))
      }).await?;
      driver.associate(&file).map_err(|error: io::Error| db7_err::with_path(p!(FV5RJcTqEk), error, &path))?;
      Ok(Box::new(WindowsAsyncFile { file: Arc::new(file), path, driver, gate: Arc::new(async_lock::Mutex::new(())) }) as Box<dyn StorageFile>)
    })
  }
}

impl StorageFile for WindowsAsyncFile {
  #[rustfmt::skip]
  fn size_bytes(&self) -> FileFuture<'_, u64> {

    let path: PathBuf = self.path.clone();
    self.schedule(move |file: Arc<File>| file.metadata().map(|metadata: std::fs::Metadata| metadata.len()).map_err(|error: io::Error| db7_err::with_path(p!(D13D07tWBR), error, &path)))
  }

  #[rustfmt::skip]
  fn set_len(&self, len: u64) -> FileFuture<'_, ()> {

    let path: PathBuf = self.path.clone();
    Box::pin(async move {
      self.schedule(move |file: Arc<File>| file.set_len(len).map_err(|error: io::Error| db7_err::with_path(p!(fRa6VcrZH6), error, &path))).await
          .map_err(|error: io::Error| db7_err::with_parameter(error, db7_err::ErrorParameter::Unsigned { name: "length", value: len }))
    })
  }

  #[rustfmt::skip]
  fn read_exact_at(&self, offset: u64, bytes: Vec<u8>) -> FileFuture<'_, Vec<u8>> {

    let size: usize = bytes.len();
    Box::pin(async move {
      let guard: async_lock::MutexGuardArc<()> = self.lock_gate().await.map_err(|error: io::Error| db7_err::with_parameters(error, [db7_err::ErrorParameter::Unsigned { name: "offset", value: offset }, db7_err::ErrorParameter::Unsigned { name: "size", value: size as u64 }]))?;
      self.driver.read(self.file.clone(), offset, bytes, guard).await.map_err(|error: io::Error| file_error(p!(HsDRJ63Nd1), error, &self.path, offset, size))
    })
  }

  #[rustfmt::skip]
  fn write_all_at(&self, offset: u64, bytes: Vec<u8>) -> FileFuture<'_, ()> {

    let size: usize = bytes.len();
    Box::pin(async move {
      let guard: async_lock::MutexGuardArc<()> = self.lock_gate().await.map_err(|error: io::Error| db7_err::with_parameters(error, [db7_err::ErrorParameter::Unsigned { name: "offset", value: offset }, db7_err::ErrorParameter::Unsigned { name: "size", value: size as u64 }]))?;
      self.driver.write(self.file.clone(), offset, bytes, guard).await.map_err(|error: io::Error| file_error(p!(mLr6LRbSzA), error, &self.path, offset, size))
    })
  }

  #[rustfmt::skip]
  fn sync_data(&self) -> FileFuture<'_, ()> {

    let path: PathBuf = self.path.clone();
    self.schedule(move |file: Arc<File>| file.sync_data().map_err(|error: io::Error| db7_err::with_path(p!(XIzbPEphgQ), error, &path)))
  }

  #[rustfmt::skip]
  fn sync_all(&self) -> FileFuture<'_, ()> {

    let path: PathBuf = self.path.clone();
    self.schedule(move |file: Arc<File>| file.sync_all().map_err(|error: io::Error| db7_err::with_path(p!(NUYPsQQG4u), error, &path)))
  }

  #[rustfmt::skip]
  fn try_lock(&self) -> FileFuture<'_, ()> {

    let path: PathBuf = self.path.clone();
    self.schedule(move |file: Arc<File>| file.try_lock().map_err(|error: std::fs::TryLockError| db7_err::with_path(p!(ghDlPHiN3w), io::Error::from(error), &path)))
  }
}

#[rustfmt::skip]
fn file_error(place: db7_err::PlaceId, error: io::Error, path: &Path, offset: u64, size: usize) -> io::Error {

  db7_err::with_parameters(db7_err::with_path(place, error, path), [db7_err::ErrorParameter::Unsigned { name: "offset", value: offset }, db7_err::ErrorParameter::Unsigned { name: "size", value: size as u64 }])
}

#[cfg(test)]
#[path = "windows_file_system_aatst.rs"]
mod tests;
