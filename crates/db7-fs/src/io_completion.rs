//! Завершение асинхронных операций, которые нельзя прерывать на промежуточном состоянии.
//!
//! Независимая задача удерживает её ресурсы после отмены ожидающей future.

use std::{future::Future, io};

use db7_err::p;

/// Выполняет операцию до конца, даже если вызывающий код перестал ожидать результат.
#[rustfmt::skip]
pub async fn complete_io<T: Send + 'static>(operation_name: &'static str, operation: impl Future<Output = io::Result<T>> + Send + 'static) -> io::Result<T> {

  let (sender, receiver): (async_channel::Sender<io::Result<T>>, async_channel::Receiver<io::Result<T>>) = async_channel::bounded(1);
  async_global_executor::spawn(async move {
    let result: io::Result<T> = operation.await;
    let _: Result<(), async_channel::SendError<io::Result<T>>> = sender.send(result).await;
  }).detach();

  receiver.recv().await.map_err(|error: async_channel::RecvError| db7_err::with_parameter(db7_err::reclassify(p!(Kp1w3gR6vQ), db7_err::ErrorCode::FileIoTaskStopped, io::ErrorKind::Other, "I/O operation stopped", io::Error::other(error)), db7_err::ErrorParameter::Text { name: "operation", value: operation_name.into() }))?
}
