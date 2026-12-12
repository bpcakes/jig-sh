use super::*;

#[test]
fn unknown_future_events_are_ignored() {
    let (_temp, ctx) = context();
    let (started, _lease) = start_run(&ctx, plan()).unwrap();
    append_event(
        &ctx,
        RunEventRecord {
            id: "run_event_future".into(),
            run_id: started.result.run_id.clone(),
            event: "future_annotation".into(),
            timestamp_ms: now_ms(),
            plan: None,
            target: None,
            result: None,
            conclusion: None,
        },
    )
    .unwrap();

    assert_eq!(
        run_by_id(&ctx, &started.result.run_id)
            .unwrap()
            .result
            .status,
        RunStatus::Queued
    );
}

#[test]
fn corrupt_known_lifecycle_is_rejected() {
    let (_temp, ctx) = context();
    let (started, _lease) = start_run(&ctx, plan()).unwrap();
    complete_run(&ctx, &started.result.run_id, RunConclusion::Success).unwrap();

    let error = run_by_id(&ctx, &started.result.run_id).unwrap_err();
    assert!(error.to_string().contains("before every target"));
}
