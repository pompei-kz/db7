//! Средства управления драйвером io_uring в тестах.
//!
//! Позволяют имитировать прекращение приёма запросов.

use super::LinuxUring;

impl LinuxUring {
  /// Имитирует остановку драйвера.
  #[rustfmt::skip]
  pub(crate) fn close_for_tests(&self) {

    self.requests.close();
  }
}
