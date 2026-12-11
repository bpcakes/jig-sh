use crate::Home;
use serde_json::json;
use std::path::PathBuf;

use super::*;

struct ProbeFailure {
    blocks_handoff: bool,
    wait_for_cancel: bool,
    panic: bool,
}

impl InspectionSource for ProbeFailure {
    fn error_blocks_handoff(&self) -> bool {
        self.blocks_handoff
    }

    fn inspect(
        &self,
        _: &mut dyn FnMut(HomeUpdate) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        while self.wait_for_cancel && !cancelled() {
            std::thread::yield_now();
        }
        assert!(!self.panic, "example inspection panic");
        Err("example probe failure".into())
    }
}

#[test]
fn completed_probe_failure_blocks_picker_input_only_when_handoff_is_unsafe() {
    for (blocks_handoff, panic) in [(true, false), (false, false), (true, true), (false, true)] {
        let expected = if panic {
            "jig-agent-inspection worker panicked"
        } else {
            "example probe failure"
        };
        let mut worker = InspectionWorker::spawn(
            Arc::new(ProbeFailure {
                blocks_handoff,
                wait_for_cancel: false,
                panic,
            }),
            Arc::new(|| false),
        )
        .unwrap();
        let mut app = App::codex(Vec::new(), Vec::new());
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut redraw = deadline;
        loop {
            assert!(Instant::now() < deadline);
            let result = prepare_for_input(
                &mut app,
                &mut worker,
                &mut false,
                &mut redraw,
                Instant::now(),
                |_| Ok(()),
            );
            if let Err(error) = result {
                assert!(blocks_handoff);
                assert_eq!(error.to_string(), expected);
                break;
            }
            if app.inspection_finished {
                assert!(!blocks_handoff);
                assert_eq!(app.inspection_error.as_deref(), Some(expected));
                break;
            }
            std::thread::yield_now();
        }
    }
}

#[test]
fn early_selection_checks_the_probe_result_after_cancelling_and_joining() {
    for (blocks_handoff, panic) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut worker = InspectionWorker::spawn(
            Arc::new(ProbeFailure {
                blocks_handoff,
                wait_for_cancel: true,
                panic,
            }),
            Arc::new(|| false),
        )
        .unwrap();
        assert!(worker.try_finish().is_none());
        assert_eq!(worker.cancel_and_finish().is_err(), blocks_handoff);
    }
}

#[test]
fn inspection_update_is_drawn_before_a_queued_enter_can_select_it() {
    let homes = vec![Home {
        path: PathBuf::from("/tmp/.codex-work"),
        name: "codex-work".into(),
        current: true,
    }];
    let mut app = App::codex(homes, Vec::new());
    for character in "person@example.com".chars() {
        app.push_filter(character);
    }
    assert_eq!(app.selected_path(), None);

    let (sender, updates) = mpsc::channel();
    sender
        .send(HomeUpdate {
            index: 0,
            details: json!({
                "account": {
                    "type": "chatgpt",
                    "email": "person@example.com",
                    "plan_type": "pro"
                },
                "status": "authenticated",
                "rate_limits": [],
                "inspection_error": null,
                "usage_error": null
            }),
        })
        .unwrap();
    let mut worker = InspectionWorker {
        updates,
        worker: None,
        error_blocks_handoff: false,
    };
    let mut dirty = false;
    let now = Instant::now();
    let mut next_redraw = now + Duration::from_secs(1);
    let mut rendered_selection = None;

    prepare_for_input(
        &mut app,
        &mut worker,
        &mut dirty,
        &mut next_redraw,
        now,
        |app| {
            rendered_selection = app.selected_path();
            Ok(())
        },
    )
    .unwrap();

    assert_eq!(rendered_selection, Some(PathBuf::from("/tmp/.codex-work")));
    assert!(!dirty);
    assert_eq!(
        handle_key(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        Action::Select
    );
    assert_eq!(app.selected_path(), rendered_selection);
}

#[test]
fn completed_inspection_still_redraws_when_the_refresh_deadline_arrives() {
    let mut app = App::codex(Vec::new(), Vec::new());
    app.finish_inspection(None);
    let (_sender, updates) = mpsc::channel();
    let mut worker = InspectionWorker {
        updates,
        worker: None,
        error_blocks_handoff: false,
    };
    let mut dirty = false;
    let now = Instant::now();
    let mut next_redraw = now;
    let mut draws = 0;

    prepare_for_input(
        &mut app,
        &mut worker,
        &mut dirty,
        &mut next_redraw,
        now,
        |_| {
            draws += 1;
            Ok(())
        },
    )
    .unwrap();

    assert_eq!(draws, 1);
    assert!(next_redraw > now);
}
