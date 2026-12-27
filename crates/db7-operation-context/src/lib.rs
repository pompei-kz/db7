//! Операционные асинхронных задач сервера.
//!
//! Координирует снимки, транзакции и работу с версиями физических таблиц.

mod aa_context;
mod cleanup;
mod manager;
mod operation_context;
mod visibility;

pub use aa_context::{OperationContextGuard, OperationContextHandle, OperationContextId, Snapshot, SnapshotId};
pub use db7_storage::RowVersionRef;
pub use manager::{OperationContextManager, OperationDatabase};
pub use operation_context::OperationContext;

#[cfg(test)]
#[path = "operation_context_aatst.rs"]
mod tests;
