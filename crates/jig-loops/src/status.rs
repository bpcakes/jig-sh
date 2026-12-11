//! Wire types for `jig loop status`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct StatusLoopObservation {
    pub ok: bool,
    pub command: String,
    pub workflows: Vec<StatusLoopWorkflow>,
    pub leases: Vec<LoopLease>,
    pub attempts: Vec<StatusLoopAttempt>,
    pub scheduled_occurrences: Vec<StatusScheduledOccurrence>,
    pub waiting_attempts: Vec<StatusLoopAttempt>,
    pub state_error_count: u64,
    pub state_errors: Vec<LoopStateError>,
    pub needs_attention: StatusLoopAttention,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct StatusLoopAttention {
    pub exhausted_attempts: Vec<StatusLoopAttempt>,
    pub scheduled_occurrences: Vec<StatusScheduledOccurrence>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct StatusLoopWorkflow {
    pub id: String,
    pub kind: String,
    pub enabled: bool,
    pub configured: bool,
    pub lease_ttl_seconds: u64,
    pub max_attempts: u32,
    pub backoff_seconds: u64,
    pub codex_home_configured: Option<String>,
    pub schedule: Option<LoopSchedule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule_state: Option<LoopScheduleState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule_state_error: Option<String>,
    pub codex_task: Option<LoopCodexTask>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct StatusLoopAttempt {
    pub key: String,
    pub workflow_id: String,
    pub item_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_item_version: Option<String>,
    pub attempts: u32,
    pub max_attempts: u32,
    pub last_attempt_ms: u64,
    pub next_eligible_ms: u64,
    pub exhausted: bool,
    pub last_status: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct StatusScheduledOccurrence {
    pub occurrence_id: String,
    pub workflow_id: String,
    pub scheduled_at_ms: u64,
    pub owner: String,
    pub claim_expires_at_ms: u64,
    pub started_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uses_shared_checkout: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledged_at_ms: Option<u64>,
    pub status: String,
    /// The occurrence invoked a worker; `jig loop show` reports the run.
    #[serde(default)]
    pub worker_invoked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct LoopSchedule {
    pub cron: String,
    pub timezone: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct LoopScheduleState {
    pub due_at_ms: Option<u64>,
    pub next_at_ms: u64,
    pub last_scheduled_at_ms: Option<u64>,
    pub last_status: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct LoopCodexTask {
    pub prompt_file: String,
    pub model: Option<String>,
    pub sandbox: String,
    pub checkout: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct LoopLease {
    pub key: String,
    pub owner: String,
    pub acquired_at_ms: u64,
    pub expires_at_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct LoopStateError {
    pub kind: String,
    pub workflow_id: Option<String>,
    pub error: String,
}
