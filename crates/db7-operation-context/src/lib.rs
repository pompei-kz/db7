//! Операционные асинхронных задач сервера.
//!
//! Координирует снимки, транзакции и работу с версиями физических таблиц.
//! Каждой задаче принадлежит отдельная операционная с единственным владельцем;
//! общие ресурсы БД синхронизируются независимо от неё.

mod aa_context;
mod cleanup;
mod manager;
mod operation_context;
mod operation_context_handle;
mod visibility;

pub use aa_context::{OperationContextId, Snapshot, SnapshotId};
pub use db7_storage::RowVersionRef;
pub use manager::{OperationContextManager, OperationDatabase};
pub use operation_context::OperationContext;
pub use operation_context_handle::OperationContextHandle;

#[cfg(test)]
#[path = "operation_context_aatst.rs"]
mod tests;
