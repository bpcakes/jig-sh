use jig_context::test_support::TestRepoBuilder;
use jig_contract::{
    ActionIntent, ActionRunner, PlannedTarget, RunConclusion, RunPlan, RunStatus, SourceIdentity,
};
use tempfile::tempdir;

use super::*;
use crate::jsonl::with_jsonl_write_lock;
mod lifecycle;

fn context() -> (tempfile::TempDir, RepoContext) {
    let temp = tempdir().unwrap();
    TestRepoBuilder::new(temp.path())
        .required_commands(["rust_test_command"])
        .write();
    let ctx = RepoContext::load_from(temp.path()).unwrap();
    (temp, ctx)
}

fn plan() -> RunPlan {
    let target: TargetId = "repo:test".parse().unwrap();
    RunPlan::new(
        "run-plan_1",
        "sha256:config",
        SourceIdentity::new(Some("abc".into()), "sha256:worktree"),
        vec![PlannedTarget::new(
            target.clone(),
            ActionIntent::Check,
            ActionRunner::command("test"),
            "sha256:input",
        )],
        vec![vec![target]],
    )
}

#[test]
fn lifecycle_round_trips_from_append_only_events() {
    let (_temp, ctx) = context();
    let (started, _lease) = start_run(&ctx, plan()).unwrap();
    let run_id = started.result.run_id;
    let target: TargetId = "repo:test".parse().unwrap();

    mark_run_running(&ctx, &run_id).unwrap();
    mark_target_started(&ctx, &run_id, target.clone()).unwrap();
    let mut result = TargetRunResult::queued(target, "sha256:config", "sha256:input");
    result.status = RunStatus::Completed;
    result.conclusion = Some(RunConclusion::Success);
    result.started_at_ms = Some(2);
    result.ended_at_ms = Some(3);
    result.exit_code = Some(0);
    record_target_result(&ctx, &run_id, result).unwrap();
    complete_run(&ctx, &run_id, RunConclusion::Success).unwrap();

    let reloaded = run_by_id(&ctx, &run_id).unwrap();
    assert_eq!(reloaded.result.status, RunStatus::Completed);
    assert_eq!(reloaded.result.conclusion, Some(RunConclusion::Success));
    assert_eq!(
        reloaded.result.targets[0].conclusion,
        Some(RunConclusion::Success)
    );
}

#[test]
fn reverse_lookup_reopens_the_run_journal_after_atomic_replacement() {
    let (_temp, ctx) = context();
    let (started, lease) = start_run(&ctx, plan()).unwrap();
    let run_id = started.result.run_id;
    complete_run(&ctx, &run_id, RunConclusion::Success).unwrap();
    drop(lease);
    let path = ctx.state_file(RUNS_FILE);
    let mut replaced = false;

    let events = read_run_events_reverse_with_lock(&path, &run_id, |file| {
        if !replaced {
            replaced = true;
            with_jsonl_write_lock(&path, |guard| {
                super::super::jsonl::write_jsonl_locked::<RunEventRecord>(guard, &path, &[])
            })
            .map_err(|error| std::io::Error::other(format!("{error:#}")))?;
        }
        fs4::fs_std::FileExt::lock_shared(file)
    })
    .unwrap();

    assert!(replaced);
    assert!(events.is_empty());
}

#[test]
fn abandoned_run_recovery_preserves_a_prior_target_failure() {
    let (_temp, ctx) = context();
    let failed_target: TargetId = "repo:lint".parse().unwrap();
    let unfinished_target: TargetId = "repo:test".parse().unwrap();
    let plan = RunPlan::new(
        "run-plan_recovery",
        "sha256:config",
        SourceIdentity::new(Some("abc".into()), "sha256:worktree"),
        vec![
            PlannedTarget::new(
                failed_target.clone(),
                ActionIntent::Check,
                ActionRunner::command("test"),
                "sha256:lint-input",
            ),
            PlannedTarget::new(
                unfinished_target.clone(),
                ActionIntent::Check,
                ActionRunner::command("test"),
                "sha256:test-input",
            ),
        ],
        vec![vec![failed_target.clone(), unfinished_target]],
    );
    let (started, _lease) = start_run(&ctx, plan).unwrap();
    let run_id = started.result.run_id;
    mark_run_running(&ctx, &run_id).unwrap();
    mark_target_started(&ctx, &run_id, failed_target.clone()).unwrap();
    let mut failed = TargetRunResult::queued(failed_target, "sha256:config", "sha256:lint-input");
    failed.status = RunStatus::Completed;
    failed.conclusion = Some(RunConclusion::Failure);
    failed.ended_at_ms = Some(3);
    failed.exit_code = Some(1);
    record_target_result(&ctx, &run_id, failed).unwrap();

    block_nonterminal_run(&ctx, &run_id, "worker stopped").unwrap();

    let recovered = run_by_id(&ctx, &run_id).unwrap();
    assert_eq!(recovered.result.conclusion, Some(RunConclusion::Failure));
    assert_eq!(
        recovered.result.targets[0].conclusion,
        Some(RunConclusion::Failure)
    );
    assert_eq!(
        recovered.result.targets[1].conclusion,
        Some(RunConclusion::Blocked)
    );
}

#[test]
fn start_run_rejects_execution_layers_that_do_not_cover_the_plan() {
    let (_temp, ctx) = context();
    let mut invalid = plan();
    invalid.execution_layers.clear();

    let error = start_run(&ctx, invalid)
        .err()
        .expect("invalid execution layers must be rejected");

    assert!(
        error
            .to_string()
            .contains("execution layers omit planned target(s): repo:test")
    );
    assert!(!ctx.state_file(RUNS_FILE).exists());
    assert!(!ctx.root().join(RUN_LEASE_DIR).exists());
}

#[test]
fn run_lookup_only_deserializes_full_events_for_the_requested_run() {
    let (_temp, ctx) = context();
    let (_first, _first_lease) = start_run(&ctx, plan()).unwrap();
    let (second, _second_lease) = start_run(&ctx, plan()).unwrap();
    FULL_RUN_EVENT_PARSE_COUNT.with(|counter| counter.set(0));
    RUN_EVENT_IDENTITY_PARSE_COUNT.with(|counter| counter.set(0));

    let loaded = run_by_id(&ctx, &second.result.run_id).unwrap();

    assert_eq!(loaded.result.run_id, second.result.run_id);
    FULL_RUN_EVENT_PARSE_COUNT.with(|counter| assert_eq!(counter.get(), 1));
    RUN_EVENT_IDENTITY_PARSE_COUNT.with(|counter| assert_eq!(counter.get(), 1));
}

#[test]
fn reverse_run_lookup_handles_records_larger_than_the_read_chunk() {
    let (_temp, ctx) = context();
    let mut large_plan = plan();
    large_plan.selectors = vec!["x".repeat(REVERSE_RUN_READ_CHUNK * 2)];
    let (started, _lease) = start_run(&ctx, large_plan).unwrap();

    let loaded = run_by_id(&ctx, &started.result.run_id).unwrap();

    assert_eq!(loaded.result.run_id, started.result.run_id);
    assert_eq!(loaded.plan.selectors[0].len(), REVERSE_RUN_READ_CHUNK * 2);
}

#[test]
fn run_lookup_rejects_an_unterminated_final_record() {
    let (_temp, ctx) = context();
    let (started, _lease) = start_run(&ctx, plan()).unwrap();
    let path = ctx.state_file(RUNS_FILE);
    let mut bytes = fs::read(&path).unwrap();
    assert_eq!(bytes.pop(), Some(b'\n'));
    fs::write(&path, bytes).unwrap();

    let error = run_by_id(&ctx, &started.result.run_id).unwrap_err();

    assert!(error.to_string().contains("not newline-terminated"));
}

#[test]
fn reverse_run_lookup_rejects_an_escape_rewritten_key_and_value() {
    let (_temp, ctx) = context();
    let (started, _lease) = start_run(&ctx, plan()).unwrap();
    append_event(
        &ctx,
        RunEventRecord {
            id: "run_event_duplicate_queued".into(),
            run_id: started.result.run_id.clone(),
            event: EVENT_QUEUED.into(),
            timestamp_ms: now_ms(),
            plan: Some(plan()),
            target: None,
            result: None,
            conclusion: None,
        },
    )
    .unwrap();
    let path = ctx.state_file(RUNS_FILE);
    let rewritten = fs::read_to_string(&path).unwrap().replacen(
        "\"run_id\":\"run_",
        "\"run\\u005fid\" : \"\\u0072un_",
        1,
    );
    fs::write(&path, rewritten).unwrap();

    let error = run_by_id(&ctx, &started.result.run_id).unwrap_err();

    assert!(error.to_string().contains("more than one queued event"));
}

#[test]
fn cancellation_requests_are_idempotent() {
    let (_temp, ctx) = context();
    let (started, _lease) = start_run(&ctx, plan()).unwrap();
    let run_id = started.result.run_id;

    let first = request_run_cancel(&ctx, &run_id).unwrap();
    let second = request_run_cancel(&ctx, &run_id).unwrap();

    assert!(first.cancel_requested);
    assert!(second.cancel_requested);
    let events = std::fs::read_to_string(ctx.state_file(RUNS_FILE)).unwrap();
    assert_eq!(events.matches(EVENT_CANCEL_REQUESTED).count(), 1);
}

#[test]
fn queued_runs_keep_a_stable_lease_inode_after_reconciliation() {
    let (_temp, ctx) = context();
    let (started, lease) = start_run(&ctx, plan()).unwrap();
    let run_id = started.result.run_id;
    let lease_path = ctx
        .root()
        .join(RUN_LEASE_DIR)
        .join(format!("{run_id}.lock"));

    assert!(lease_path.exists());
    let inspected = reconcile_run_for_inspection(&ctx, &run_id).unwrap();
    assert_eq!(inspected.result.status, RunStatus::Queued);

    drop(lease);
    assert!(lease_path.exists());
    let recovered = reconcile_run_for_inspection(&ctx, &run_id).unwrap();
    assert_eq!(recovered.result.status, RunStatus::Completed);
    assert_eq!(recovered.result.conclusion, Some(RunConclusion::Blocked));
    assert!(lease_path.exists());
}

#[test]
fn dropping_a_run_lease_unlocks_before_inherited_descriptors_close() {
    let (_temp, ctx) = context();
    let (started, lease) = start_run(&ctx, plan()).unwrap();
    let inherited_descriptor = lease._file.try_clone().unwrap();

    drop(lease);
    let recovered = reconcile_run_for_inspection(&ctx, &started.result.run_id).unwrap();

    assert_eq!(recovered.result.status, RunStatus::Completed);
    assert_eq!(recovered.result.conclusion, Some(RunConclusion::Blocked));
    drop(inherited_descriptor);
}

#[test]
fn concurrent_reconciliation_appends_one_terminal_event() {
    use std::sync::{Arc, Barrier};

    let (_temp, ctx) = context();
    let (started, lease) = start_run(&ctx, plan()).unwrap();
    let run_id = started.result.run_id;
    drop(lease);

    let worker_count = 8;
    let barrier = Arc::new(Barrier::new(worker_count));
    let handles = (0..worker_count)
        .map(|_| {
            let ctx = ctx.clone();
            let run_id = run_id.clone();
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                reconcile_run_for_inspection(&ctx, &run_id).unwrap()
            })
        })
        .collect::<Vec<_>>();

    for handle in handles {
        let run = handle.join().unwrap();
        // One reconciler appends blocked target results before its terminal
        // event while holding the worker lease. Concurrent inspectors may
        // therefore observe that valid in-progress recovery state.
        assert!(matches!(
            run.result.status,
            RunStatus::Queued | RunStatus::Running | RunStatus::Completed
        ));
    }
    let recovered = reconcile_run_for_inspection(&ctx, &run_id).unwrap();
    assert_eq!(recovered.result.status, RunStatus::Completed);
    assert_eq!(recovered.result.conclusion, Some(RunConclusion::Blocked));
    let terminal_events = fs::read_to_string(ctx.state_file(RUNS_FILE))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<RunEventRecord>(line).unwrap())
        .filter(|event| event.run_id == run_id && event.event == EVENT_COMPLETED)
        .count();
    assert_eq!(terminal_events, 1);
}

#[test]
fn cancellation_observed_after_completion_does_not_corrupt_the_run() {
    let (_temp, ctx) = context();
    let (started, _lease) = start_run(&ctx, plan()).unwrap();
    let run_id = started.result.run_id;
    let target: TargetId = "repo:test".parse().unwrap();
    let mut result = TargetRunResult::queued(target, "sha256:config", "sha256:input");
    result.status = RunStatus::Completed;
    result.conclusion = Some(RunConclusion::Success);
    record_target_result(&ctx, &run_id, result).unwrap();
    complete_run(&ctx, &run_id, RunConclusion::Success).unwrap();

    append_simple_event(&ctx, &run_id, EVENT_CANCEL_REQUESTED, None, None).unwrap();
    let reloaded = run_by_id(&ctx, &run_id).unwrap();

    assert_eq!(reloaded.result.status, RunStatus::Completed);
    assert_eq!(reloaded.result.conclusion, Some(RunConclusion::Success));
    assert!(!reloaded.cancel_requested);
}
