//! Средства управления драйвером IOCP в тестах.
//!
//! Позволяют имитировать прекращение приёма запросов.

use super::WindowsIocp;

impl WindowsIocp {
  /// Имитирует остановку драйвера.
  #[rustfmt::skip]
  pub(crate) fn close_for_tests(&self) {

    self.requests.close();
  }
}
