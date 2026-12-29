//! Реализация запуска и остановки сервера.
//!
//! Рабочий поток периодически пишет сообщения о состоянии. Обработчик Ctrl+C передаёт ему сигнал завершения.

use db7_err::p;

use std::{
  error::Error,
  io::{self, Write},
  sync::{
    Arc,
    mpsc::{self, RecvTimeoutError},
  },
  thread,
  time::Duration,
};

use db7_operation_context::{OperationContext, OperationContextManager, OperationDatabase};

const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(3);

/// Сервер с единым менеджером операционных для асинхронных задач.
#[derive(Default)]
#[rustfmt::skip]
pub struct Server {

  /// Операционные задач сервера.
  contexts: OperationContextManager,
}

impl Server {
  /// Возвращает менеджер для выдачи и завершения операционной задачей сервера.
  pub fn operation_contexts(&self) -> &OperationContextManager {
    &self.contexts
  }

  /// Выполняет запрос в выделенной операционной и закрывает её, в том числе при ошибке обработчика.
  pub async fn handle_request<T>(&self,
                                 database: Arc<OperationDatabase>,
                                 request: impl AsyncFnOnce(&mut OperationContext) -> io::Result<T>)
                                 -> io::Result<T> {
    self.contexts
        .execute(database, request)
        .await
  }
}

/// Запускает сервер и пишет сообщения о его состоянии в `output` каждые три секунды.
/// После Ctrl+C дожидается завершения рабочего потока и сбрасывает буфер вывода.
///
/// Возвращает ошибку установки обработчика сигнала, записи вывода или завершения рабочего потока.
pub fn run(output: &mut (impl Write + Send)) -> Result<(), Box<dyn Error>> {
  let (stop, shutdown): (mpsc::Sender<()>, mpsc::Receiver<()>) = mpsc::channel();
  ctrlc::set_handler(move || {
    let _ = stop.send(());
  }).map_err(|error: ctrlc::Error| {
      db7_err::with_parameter(db7_err::other(p!(hgfY5mbElj), db7_err::ErrorCode::SignalHandlerRegistrationFailed, error),
                              db7_err::ErrorParameter::Text { name: "signal", value: "Ctrl+C".into() })
    })?;

  thread::scope(|scope: &thread::Scope<'_, '_>| {
    scope.spawn(|| heartbeat(output, shutdown))
         .join()
         .map_err(|payload: Box<dyn std::any::Any + Send>| {
           let reason: &str = payload.downcast_ref::<&str>()
                                     .copied()
                                     .or_else(|| {
                                       payload.downcast_ref::<String>()
                                              .map(String::as_str)
                                     })
                                     .unwrap_or("неизвестная причина паники");
           db7_err::with_parameters(db7_err::other(p!(WvSH9Em4dS),
                                                   db7_err::ErrorCode::ServerThreadPanicked,
                                                   "Поток сервера аварийно завершился."),
                                    [db7_err::ErrorParameter::Text { name: "thread", value: "heartbeat".into() },
                                     db7_err::ErrorParameter::Text { name: "panic", value: reason.to_owned() }])
         })?
  })?;

  writeln!(output, "Сервер db7 завершает работу.").map_err(|error: io::Error| {
                                                    db7_err::with_operation(p!(LJEdz3yl6w), error, "запись сообщения о завершении сервера")
                                                  })?;
  output.flush()
        .map_err(|error: io::Error| db7_err::with_operation(p!(mY72Tq6JWx), error, "сброс завершающего сообщения сервера"))?;
  Ok(())
}

fn heartbeat(output: &mut impl Write, shutdown: mpsc::Receiver<()>) -> io::Result<()> {
  writeln!(output, "Сервер db7 запущен.").map_err(|error: io::Error| {
                                           db7_err::with_operation(p!(d1p5HAzBoD), error, "запись сообщения о запуске сервера")
                                         })?;
  output.flush()
        .map_err(|error: io::Error| db7_err::with_operation(p!(Rc6Ew84Vnd), error, "сброс сообщения о запуске сервера"))?;

  while let Err(RecvTimeoutError::Timeout) = shutdown.recv_timeout(HEARTBEAT_INTERVAL) {
    writeln!(output, "Сервер db7 работает.").map_err(|error: io::Error| {
                                              db7_err::with_operation(p!(G7gM8s9QCw), error, "запись сообщения о состоянии сервера")
                                            })?;
    output.flush()
          .map_err(|error: io::Error| db7_err::with_operation(p!(isXXind9NU), error, "сброс сообщения о состоянии сервера"))?;
  }

  Ok(())
}
