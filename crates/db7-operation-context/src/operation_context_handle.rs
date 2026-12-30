//! Единоличное владение операционной и передача её на очистку.

use std::{
  io,
  ops::{Deref, DerefMut},
};

use crate::{OperationContext, OperationContextManager};

/// Единственный владелец операционной одной задачи.
///
/// Значение нельзя клонировать. При его перемещении владение переходит целиком;
/// для изменения операционной требуется исключительный доступ. Перед завершением
/// работы вызовите [`Self::close`]. Если владелец сброшен без закрытия, в том
/// числе при отмене задачи, менеджер получает операционную для очистки.
#[rustfmt::skip]
pub struct OperationContextHandle<'a> {

  /// Операционная до закрытия или передачи менеджеру.
  context: Option<OperationContext>,

  /// Менеджер остаётся доступен, пока существует владелец.
  manager: &'a OperationContextManager,
}

impl<'a> OperationContextHandle<'a> {
  pub(crate) fn new(context: OperationContext, manager: &'a OperationContextManager) -> Self {
    //
    Self { context: Some(context), manager }
  }

  /// Отменяет незавершённую транзакцию и закрывает операционную.
  ///
  /// При ошибке или отмене закрытия операционная передаётся менеджеру для повтора.
  pub async fn close(mut self) -> io::Result<()> {
    //
    self.context.as_mut().expect("operation context already closed").close().await?;
    self.context.take();
    Ok(())
  }
}

impl Deref for OperationContextHandle<'_> {
  type Target = OperationContext;

  fn deref(&self) -> &Self::Target {
    //
    self.context.as_ref().expect("operation context already closed")
  }
}

impl DerefMut for OperationContextHandle<'_> {
  fn deref_mut(&mut self) -> &mut Self::Target {
    //
    self.context.as_mut().expect("operation context already closed")
  }
}

impl Drop for OperationContextHandle<'_> {
  fn drop(&mut self) {
    //
    if let Some(context) = self.context.take() {
      self.manager.abandon(context);
    }
  }
}
