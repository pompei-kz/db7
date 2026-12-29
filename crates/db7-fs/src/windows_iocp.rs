//! Драйвер позиционного файлового ввода-вывода Windows через IOCP.
//!
//! Очередь удерживает файловый дескриптор, буфер и OVERLAPPED до получения уведомления о завершении.

use std::{fs::File, io, os::windows::io::AsRawHandle, ptr, sync::Arc, thread};

use db7_err::{ErrorCode, p};
use windows_sys::Win32::{
  Foundation::{CloseHandle, ERROR_HANDLE_EOF, ERROR_IO_PENDING, HANDLE, INVALID_HANDLE_VALUE},
  Storage::FileSystem::{ReadFile, WriteFile},
  System::{
    IO::{CreateIoCompletionPort, GetQueuedCompletionStatus, OVERLAPPED, OVERLAPPED_0, OVERLAPPED_0_0},
    Threading::INFINITE,
  },
};

/// Результат завершённой файловой операции.
type OperationResult = io::Result<Vec<u8>>;

/// Направление позиционной операции.
#[rustfmt::skip]
enum Direction {

  /// Чтение данных из файла.
  Read,

  /// Запись данных в файл.
  Write,
}

/// Запрос, владеющий ресурсами до завершения операции.
#[rustfmt::skip]
struct Request {

  /// Открытый файл.
  file: Arc<File>,

  /// Буфер ввода-вывода.
  bytes: Vec<u8>,

  /// Смещение начала операции.
  offset: u64,

  /// Направление операции.
  direction: Direction,

  /// Канал завершения операции.
  result: async_channel::Sender<OperationResult>,

  /// Блокировка дескриптора удерживается до завершения операции ОС.
  _guard: async_lock::MutexGuardArc<()>,
}

/// Дескриптор порта, закрываемый после завершения всех запросов.
#[rustfmt::skip]
struct CompletionPort {

  /// Значение дескриптора Windows; владение принадлежит этому объекту.
  handle: usize,
}

impl Drop for CompletionPort {
  #[rustfmt::skip]
  fn drop(&mut self) {

    // SAFETY: handle is a valid owned completion-port handle, closed exactly once here.
    unsafe { CloseHandle(self.handle as HANDLE) };
  }
}

/// Порт завершения и очередь файловых запросов.
#[rustfmt::skip]
pub(crate) struct WindowsIocp {

  /// Порт, к которому привязываются открытые файлы.
  port: Arc<CompletionPort>,

  /// Ограниченная очередь запросов.
  requests: async_channel::Sender<Request>,
}

impl WindowsIocp {
  /// Возвращает признак остановки приёма запросов.
  #[rustfmt::skip]
  pub(crate) fn is_closed(&self) -> bool {

    self.requests.is_closed()
  }

  /// Дожидается остановки приёма запросов.
  #[rustfmt::skip]
  pub(crate) async fn closed(&self) {

    self.requests.closed().await;
  }

  /// Создаёт порт и поток получения уведомлений.
  #[rustfmt::skip]
  pub(crate) fn new() -> io::Result<Self> {

    // SAFETY: INVALID_HANDLE_VALUE requests a new completion port; the remaining arguments are null/zero.
    let handle: HANDLE = unsafe { CreateIoCompletionPort(INVALID_HANDLE_VALUE, ptr::null_mut(), 0, 0) };
    if handle.is_null() { return Err(io::Error::last_os_error()); }
    let port: Arc<CompletionPort> = Arc::new(CompletionPort { handle: handle as usize });
    let (requests, receiver): (async_channel::Sender<Request>, async_channel::Receiver<Request>) = async_channel::bounded(64);
    let worker_port: Arc<CompletionPort> = port.clone();

    thread::Builder::new().name("db7-iocp".into()).spawn(move || Self::run(worker_port, receiver))?;
    Ok(Self { port, requests })
  }

  /// Привязывает файл, открытый с FILE_FLAG_OVERLAPPED, к порту завершения.
  #[rustfmt::skip]
  pub(crate) fn associate(&self, file: &File) -> io::Result<()> {

    // SAFETY: both handles are valid while file and self are borrowed.
    let result: HANDLE = unsafe { CreateIoCompletionPort(file.as_raw_handle() as HANDLE, self.port.handle as HANDLE, 0, 0) };
    if result.is_null() { return Err(io::Error::last_os_error()); }
    Ok(())
  }

  /// Читает весь буфер по смещению.
  #[rustfmt::skip]
  pub(crate) async fn read(&self, file: Arc<File>, offset: u64, bytes: Vec<u8>, guard: async_lock::MutexGuardArc<()>) -> OperationResult {

    self.submit(file, offset, bytes, Direction::Read, guard).await
  }

  /// Записывает весь буфер по смещению.
  #[rustfmt::skip]
  pub(crate) async fn write(&self, file: Arc<File>, offset: u64, bytes: Vec<u8>, guard: async_lock::MutexGuardArc<()>) -> io::Result<()> {

    self.submit(file, offset, bytes, Direction::Write, guard).await.map(|_: Vec<u8>| ())
  }

  #[rustfmt::skip]
  async fn submit(&self, file: Arc<File>, offset: u64, bytes: Vec<u8>, direction: Direction, guard: async_lock::MutexGuardArc<()>) -> OperationResult {

    let (result, receiver): (async_channel::Sender<OperationResult>, async_channel::Receiver<OperationResult>) = async_channel::bounded(1);
    let request: Request = Request { file, bytes, offset, direction, result, _guard: guard };

    self.requests.send(request).await.map_err(|_: async_channel::SendError<Request>| db7_err::other(p!(DBNspU6FAx), ErrorCode::FileIoDriverStopped, "IOCP driver is not running"))?;
    receiver.recv().await.map_err(|_: async_channel::RecvError| db7_err::other(p!(OcYiAnI4zs), ErrorCode::FileIoDriverStopped, "IOCP driver stopped before completion"))?
  }

  #[rustfmt::skip]
  fn run(port: Arc<CompletionPort>, requests: async_channel::Receiver<Request>) {

    while let Ok(mut request) = requests.recv_blocking() {
      let result: io::Result<()> = Self::execute(&port, &mut request, &requests);
      let result: OperationResult = result.map(|(): ()| request.bytes);

      let _: Result<(), async_channel::TrySendError<OperationResult>> = request.result.try_send(result);
    }
  }

  #[rustfmt::skip]
  fn execute(port: &CompletionPort, request: &mut Request, requests: &async_channel::Receiver<Request>) -> io::Result<()> {

    let mut completed: usize = 0;
    while completed < request.bytes.len() {
      let size: u32 = (request.bytes.len() - completed).min(u32::MAX as usize) as u32;
      let offset: u64 = request.offset.checked_add(completed as u64).ok_or_else(|| db7_err::new(p!(s291K87bWc), ErrorCode::FileIoOffsetOverflow, io::ErrorKind::InvalidInput, "file offset overflow"))?;
      let mut overlapped: OVERLAPPED = OVERLAPPED { Anonymous: OVERLAPPED_0 { Anonymous: OVERLAPPED_0_0 { Offset: offset as u32, OffsetHigh: (offset >> 32) as u32 } }, ..OVERLAPPED::default() };
      let ptr: *mut u8 = request.bytes[completed..].as_mut_ptr();
      let handle: HANDLE = request.file.as_raw_handle() as HANDLE;

      // SAFETY: the request owns its buffer and file and overlapped stays at this stack address
      // until the associated completion packet is received below.
      let started: i32 = unsafe { match request.direction {
        Direction::Read => ReadFile(handle, ptr, size, ptr::null_mut(), &mut overlapped),
        Direction::Write => WriteFile(handle, ptr.cast_const(), size, ptr::null_mut(), &mut overlapped),
      }};
      if started == 0 {
        let error: io::Error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
          if error.raw_os_error() == Some(ERROR_HANDLE_EOF as i32) { return Err(db7_err::reclassify(p!(jkeKEh0iia), ErrorCode::IoUnexpectedEof, io::ErrorKind::UnexpectedEof, "file ended before requested read completed", error)); }
          return Err(db7_err::with_operation(p!(eCkvgKhMee), error, "запуск файловой операции IOCP"));
        }
      }

      let mut transferred: u32 = 0;
      let mut key: usize = 0;
      let mut completed_overlapped: *mut OVERLAPPED = ptr::null_mut();
      // SAFETY: port and output pointers remain valid; this worker submits only one operation at a time.
      let success: i32 = unsafe { GetQueuedCompletionStatus(port.handle as HANDLE, &mut transferred, &mut key, &mut completed_overlapped, INFINITE) };
      if completed_overlapped.is_null() {
        let error: io::Error = io::Error::last_os_error();
        Self::fail_and_hold(port, request, requests, db7_err::with_operation(p!(ab3cQ6Qc9S), error, "ожидание завершения IOCP"), &mut overlapped);
      }
      if success == 0 {
        let error: io::Error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_HANDLE_EOF as i32) { return Err(db7_err::reclassify(p!(vKpikUrudU), ErrorCode::IoUnexpectedEof, io::ErrorKind::UnexpectedEof, "file ended before requested read completed", error)); }
        return Err(db7_err::with_operation(p!(R2SQlvRroa), error, "завершение файловой операции IOCP"));
      }
      if transferred == 0 {
        return Err(match request.direction {
          Direction::Read => db7_err::new(p!(rlZ6JuHrj5), ErrorCode::IoUnexpectedEof, io::ErrorKind::UnexpectedEof, "file ended before requested read completed"),
          Direction::Write => db7_err::new(p!(PPuyUgmGAa), ErrorCode::FileIoWriteZero, io::ErrorKind::WriteZero, "file write returned zero bytes"),
        });
      }
      completed += transferred as usize;
    }
    Ok(())
  }

  /// Завершает ожидающих вызывающих, сохраняя ресурсы операции с неизвестным состоянием.
  #[rustfmt::skip]
  fn fail_and_hold(port: &CompletionPort, request: &Request, requests: &async_channel::Receiver<Request>, error: io::Error, overlapped: &mut OVERLAPPED) -> ! {

    requests.close();
    let _: Result<(), async_channel::TrySendError<OperationResult>> = request.result.try_send(Err(error));
    while let Ok(queued) = requests.try_recv() {
      let _: Result<(), async_channel::TrySendError<OperationResult>> = queued.result.try_send(Err(db7_err::other(p!(Xo1PsjVpBA), ErrorCode::FileIoDriverStopped, "IOCP driver failed")));
    }

    // Without a completion packet the kernel may still use the file, buffer and OVERLAPPED on this stack.
    loop {
      std::hint::black_box(port);
      std::hint::black_box(request);
      std::hint::black_box(overlapped as *mut OVERLAPPED);
      thread::park();
    }
  }
}

#[cfg(test)]
#[path = "windows_iocp_for_tests.rs"]
mod test_support;
