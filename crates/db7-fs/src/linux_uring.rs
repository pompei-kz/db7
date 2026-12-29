//! Драйвер позиционного файлового ввода-вывода Linux через io_uring.
//!
//! Очередь владеет буфером и дескриптором до получения результата ядра, даже при отмене ожидающей задачи.

use std::{fs::File, io, os::fd::AsRawFd, sync::Arc, thread};

use db7_err::{ErrorCode, p};
use io_uring::{IoUring, opcode, types};

/// Результат файловой операции, передаваемый потоком драйвера.
type OperationResult = io::Result<Vec<u8>>;

/// Направление операции с файлом.
#[rustfmt::skip]
enum Direction {

  /// Прочитать данные из файла.
  Read,

  /// Записать данные в файл.
  Write,
}

/// Операция, ресурсы которой принадлежат драйверу до завершения.
#[rustfmt::skip]
struct Request {

  /// Файловый дескриптор остаётся открытым во время запроса.
  file: Arc<File>,

  /// Буфер остаётся выделенным во время запроса.
  bytes: Vec<u8>,

  /// Позиция начала операции.
  offset: u64,

  /// Направление операции.
  direction: Direction,

  /// Канал результата может быть закрыт отменившей ожидание задачей.
  result: async_channel::Sender<OperationResult>,

  /// Блокировка дескриптора удерживается до завершения операции ядром.
  _guard: async_lock::MutexGuardArc<()>,
}

/// Общая очередь запросов одного экземпляра io_uring.
#[rustfmt::skip]
pub(crate) struct LinuxUring {

  /// Поток драйвера получает запросы и передаёт их ядру.
  requests: async_channel::Sender<Request>,
}

impl LinuxUring {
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

  /// Создаёт кольцо и поток обработки, либо возвращает ошибку доступности io_uring.
  #[rustfmt::skip]
  pub(crate) fn new() -> io::Result<Self> {

    let ring: IoUring = IoUring::new(64)?;
    let (requests, receiver): (async_channel::Sender<Request>, async_channel::Receiver<Request>) = async_channel::bounded(64);

    thread::Builder::new().name("db7-io-uring".into()).spawn(move || Self::run(ring, receiver))?;
    Ok(Self { requests })
  }

  /// Читает весь буфер по заданному смещению.
  #[rustfmt::skip]
  pub(crate) async fn read(&self, file: Arc<File>, offset: u64, bytes: Vec<u8>, guard: async_lock::MutexGuardArc<()>) -> io::Result<Vec<u8>> {

    self.submit(file, offset, bytes, Direction::Read, guard).await
  }

  /// Записывает весь буфер по заданному смещению.
  #[rustfmt::skip]
  pub(crate) async fn write(&self, file: Arc<File>, offset: u64, bytes: Vec<u8>, guard: async_lock::MutexGuardArc<()>) -> io::Result<()> {

    self.submit(file, offset, bytes, Direction::Write, guard).await.map(|_: Vec<u8>| ())
  }

  #[rustfmt::skip]
  async fn submit(&self, file: Arc<File>, offset: u64, bytes: Vec<u8>, direction: Direction, guard: async_lock::MutexGuardArc<()>) -> io::Result<Vec<u8>> {

    let (result, receiver): (async_channel::Sender<OperationResult>, async_channel::Receiver<OperationResult>) = async_channel::bounded(1);
    let request: Request = Request { file, bytes, offset, direction, result, _guard: guard };

    self.requests.send(request).await.map_err(|_: async_channel::SendError<Request>| db7_err::other(p!(oF5mj2aAyV), ErrorCode::FileIoDriverStopped, "io_uring driver is not running"))?;
    receiver.recv().await.map_err(|_: async_channel::RecvError| db7_err::other(p!(z5pzbKbPu9), ErrorCode::FileIoDriverStopped, "io_uring driver stopped before completion"))?
  }

  #[rustfmt::skip]
  fn run(mut ring: IoUring, requests: async_channel::Receiver<Request>) {

    while let Ok(mut request) = requests.recv_blocking() {
      let result: io::Result<()> = Self::execute(&mut ring, &mut request, &requests);
      let result: OperationResult = result.map(|(): ()| request.bytes);

      let _: Result<(), async_channel::TrySendError<OperationResult>> = request.result.try_send(result);
    }
  }

  #[rustfmt::skip]
  fn execute(ring: &mut IoUring, request: &mut Request, requests: &async_channel::Receiver<Request>) -> io::Result<()> {

    let mut completed: usize = 0;
    while completed < request.bytes.len() {
      let size: usize = (request.bytes.len() - completed).min(u32::MAX as usize);
      let offset: u64 = request.offset.checked_add(completed as u64).ok_or_else(|| db7_err::new(p!(XdVBZdl6jC), ErrorCode::FileIoOffsetOverflow, io::ErrorKind::InvalidInput, "file offset overflow"))?;
      let ptr: *mut u8 = request.bytes[completed..].as_mut_ptr();
      let fd: types::Fd = types::Fd(request.file.as_raw_fd());
      let entry: io_uring::squeue::Entry = match request.direction {
        Direction::Read => opcode::Read::new(fd, ptr, size as u32).offset(offset).build(),
        Direction::Write => opcode::Write::new(fd, ptr.cast_const(), size as u32).offset(offset).build(),
      };

      // SAFETY: request owns the buffer and file until the completion is consumed below;
      // this thread is the only user of the ring and submits one operation at a time.
      unsafe { ring.submission().push(&entry) }.map_err(|_: io_uring::squeue::PushError| db7_err::other(p!(g8PwK1n2cD), ErrorCode::FileIoSubmissionQueueFull, "io_uring submission queue is full"))?;
      // Once queued, never release the request until the kernel confirms completion,
      // including when submit_and_wait returns an error after submitting the entry.
      let result: i32 = loop {
        if let Some(completion) = ring.completion().next() { break completion.result(); }
        match ring.submit_and_wait(1) {
          Ok(_) => (),
          Err(error) if matches!(error.kind(), io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock) => thread::yield_now(),
          Err(error) => Self::fail_and_hold(ring, request, requests, db7_err::with_operation(p!(Pfb3PeWeLg), error, "ожидание io_uring")),
        }
      };
      if result < 0 {
        let error: io::Error = io::Error::from_raw_os_error(-result);
        if error.kind() == io::ErrorKind::Interrupted { continue; }
        return Err(db7_err::with_operation(p!(fTHoYneasd), error, "позиционный ввод-вывод io_uring"));
      }
      if result == 0 {
        return Err(match request.direction {
          Direction::Read => db7_err::new(p!(womLMxRcd0), ErrorCode::IoUnexpectedEof, io::ErrorKind::UnexpectedEof, "file ended before requested read completed"),
          Direction::Write => db7_err::new(p!(n0WBDz7I7n), ErrorCode::FileIoWriteZero, io::ErrorKind::WriteZero, "file write returned zero bytes"),
        });
      }
      completed += result as usize;
    }
    Ok(())
  }

  /// Завершает ожидающих вызывающих, но удерживает неизвестно выполняемый запрос и кольцо.
  #[rustfmt::skip]
  fn fail_and_hold(ring: &mut IoUring, request: &Request, requests: &async_channel::Receiver<Request>, error: io::Error) -> ! {

    requests.close();
    let _: Result<(), async_channel::TrySendError<OperationResult>> = request.result.try_send(Err(error));
    while let Ok(queued) = requests.try_recv() {
      let _: Result<(), async_channel::TrySendError<OperationResult>> = queued.result.try_send(Err(db7_err::other(p!(bi36JTkgN5), ErrorCode::FileIoDriverStopped, "io_uring driver failed")));
    }

    // The kernel may still use this request. Keep its file, buffer, and ring alive rather than free them.
    loop {
      std::hint::black_box(&mut *ring);
      std::hint::black_box(request);
      thread::park();
    }
  }
}

#[cfg(test)]
#[path = "linux_uring_for_tests.rs"]
mod test_support;
