//! Append-only repository state under `.agent/state`: run history, execution
//! and resource leases, and read-only state diagnostics.
#[cfg(any(test, feature = "test-support"))]
pub use execution_leases::acquire_repository_execution_lease;
#[cfg(any(test, feature = "test-support"))]
pub use execution_leases::acquire_repository_execution_lease_without_wait;
pub use execution_leases::{RepositoryExecutionLease, try_acquire_repository_execution_lease};
#[cfg(test)]
use jsonl::append_jsonl;
#[cfg(test)]
use jsonl::read_jsonl;
pub use jsonl::{JsonlRecordTooLarge, RawJsonlRecord, scan_dashboard_jsonl_raw};
pub use runs::{CompletedTargetEvent, RunHistoryEvent, run_history_event};
pub use runs::{
    DurableRun, RunEventCursor, block_nonterminal_run, complete_run, mark_run_running,
    mark_target_started, reconcile_run_for_inspection, record_target_result, run_by_id,
    run_cancel_requested_since, start_run_with_event_cursor_and_execution_lease,
    start_run_with_execution_lease,
};
#[cfg(any(test, feature = "test-support"))]
pub use runs::{RunLease, request_run_cancel, start_run};
#[cfg(test)]
pub use summary::state_summary;
pub use summary::state_summary_with_cancellation;
pub use support::now_ms;
#[cfg(any(test, feature = "test-support"))]
pub use support::set_test_now_ms;

pub mod cancellation;
mod diagnostics;
mod execution_leases;
mod resource_leases;
pub use resource_leases::{ResourceClaim, ResourceClaimMode, ResourceLease};
mod jsonl;
mod privacy;
mod records;
mod runs;
mod summary;
mod support;

pub use diagnostics::state_diagnose;

#[cfg(test)]
mod tests;
