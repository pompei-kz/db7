//! Реализация запуска и остановки сервера.
//!
//! Рабочий поток периодически пишет сообщения о состоянии. Обработчик Ctrl+C передаёт ему сигнал завершения.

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
  pub async fn handle_request<T>(
    &self,
    database: Arc<OperationDatabase>,
    request: impl AsyncFnOnce(&mut OperationContext) -> io::Result<T>,
  ) -> io::Result<T> {
    self.contexts.execute(database, request).await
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
  })?;

  thread::scope(|scope: &thread::Scope<'_, '_>| {
    scope
      .spawn(|| heartbeat(output, shutdown))
      .join()
      .map_err(|_: Box<dyn std::any::Any + Send>| io::Error::other("Поток сервера аварийно завершился."))?
  })?;

  writeln!(output, "Сервер db7 завершает работу.")?;
  output.flush()?;
  Ok(())
}

fn heartbeat(output: &mut impl Write, shutdown: mpsc::Receiver<()>) -> io::Result<()> {
  writeln!(output, "Сервер db7 запущен.")?;
  output.flush()?;

  while let Err(RecvTimeoutError::Timeout) = shutdown.recv_timeout(HEARTBEAT_INTERVAL) {
    writeln!(output, "Сервер db7 работает.")?;
    output.flush()?;
  }

  Ok(())
}
