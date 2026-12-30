use std::ffi::OsString;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anyhow::Result;
use serde_json::{Value, json};

use super::{select, usage};
use crate::agent_provider::{
    AgentProvider, Choice, Discovery, HomeInspection, InspectionMode, Metadata, PreparedLaunch,
};

struct ExclusionProvider {
    excluded: Vec<bool>,
    samples: Vec<(usize, Value)>,
    exclude_native_after_revalidate: bool,
    inspect_calls: AtomicUsize,
    fail_if_inspected: bool,
    revalidated_native: AtomicBool,
    rechecked: AtomicBool,
}

struct SharedInspection {
    samples: Vec<(usize, Value)>,
    fail_if_inspected: bool,
}

impl HomeInspection for SharedInspection {
    fn inspect(
        &self,
        emit: &mut dyn FnMut(usize, Value) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        if self.fail_if_inspected {
            panic!("inspection must not run when every candidate is excluded");
        }
        for (index, value) in &self.samples {
            if cancelled() {
                break;
            }
            emit(*index, value.clone())?;
        }
        Ok(())
    }
}

impl AgentProvider for ExclusionProvider {
    type Home = usize;
    const METADATA: Metadata = Metadata {
        command: "example",
        homes_command: "example homes",
        name: "Example",
        executable: "example",
        executable_env: "JIG_EXAMPLE_BIN",
        usage: true,
        inspect_on_list: false,
        subscription_bucket: Some("example"),
    };

    fn resolve(&self, _: &Path) -> Result<Self::Home> {
        panic!("selection must retain exact provider identity")
    }

    fn discover(&self, mode: InspectionMode) -> Result<Discovery<Self::Home>> {
        assert_eq!(mode, InspectionMode::Headless);
        self.inspect_calls.fetch_add(1, Ordering::Relaxed);
        Ok(Discovery {
            choices: (0..self.excluded.len())
                .map(|index| Choice {
                    selection: index,
                    path: format!("/tmp/ExampleHome-{index}").into(),
                    name: format!("example-{index}"),
                    current: index == 0,
                    auto_excluded: self.excluded[index],
                    details: vec![],
                })
                .collect(),
            warnings: vec![],
            inspection: Some(Box::new(SharedInspection {
                samples: self.samples.clone(),
                fail_if_inspected: self.fail_if_inspected,
            })),
        })
    }

    fn revalidate(&self, home: &Self::Home) -> Result<Self::Home> {
        if *home == 0 {
            self.revalidated_native.store(true, Ordering::Relaxed);
        }
        Ok(*home)
    }

    fn is_auto_excluded(&self, home: &Self::Home) -> bool {
        self.rechecked.store(true, Ordering::Relaxed);
        self.exclude_native_after_revalidate
            && *home == 0
            && self.revalidated_native.load(Ordering::Relaxed)
    }

    fn prepare(&self, _: &Self::Home, _: &[OsString]) -> Result<PreparedLaunch> {
        panic!("selection must not launch")
    }

    fn homes_report(
        &self,
        _: bool,
        _: &(dyn Fn() -> bool + Sync),
        _: &mut dyn FnMut(usize, usize),
    ) -> Result<Value> {
        panic!("selection must not reconstruct homes from report JSON")
    }
}

#[test]
fn excluded_candidate_with_higher_headroom_is_never_selected() {
    let mut reserved_usage = usage(1.0, 1.0);
    reserved_usage["banked_resets"] = json!(9);
    // Emit a sample for the excluded candidate too: catches dropping the
    // emit/assessment exclusion guards in selection.rs.
    let provider = ExclusionProvider {
        excluded: vec![true, false],
        samples: vec![(0, reserved_usage), (1, usage(60.0, 50.0))],
        exclude_native_after_revalidate: false,
        inspect_calls: AtomicUsize::new(0),
        fail_if_inspected: false,
        revalidated_native: AtomicBool::new(false),
        rechecked: AtomicBool::new(false),
    };
    let selected = select(&provider, &|| false).unwrap();
    assert_eq!(selected.home, Some(1));
    assert_eq!(selected.report["reason"], "selected");
    assert_eq!(selected.report["selected_index"], 1);
    assert_eq!(selected.report["partial"], false);
    assert_eq!(selected.report["timed_out"], false);

    let excluded = &selected.report["candidates"][0];
    assert_eq!(excluded["assessment"]["reason"], "excluded");
    assert!(excluded["assessment"]["remaining_percent"].is_null());
    assert!(excluded["assessment"]["limiting_window"].is_null());
    assert!(excluded["observed_at"].is_null());
    assert!(excluded["banked_resets"].is_null());

    let chosen = &selected.report["candidates"][1];
    assert_eq!(chosen["assessment"]["reason"], "eligible");
    assert_eq!(chosen["assessment"]["remaining_percent"], 40.0);
    assert!(provider.rechecked.load(Ordering::Relaxed));
}

#[test]
fn all_excluded_candidates_skip_inspection_and_report_no_eligible_home() {
    // fail_if_inspected catches removing the all-excluded short-circuit before inspection.
    let provider = ExclusionProvider {
        excluded: vec![true, true],
        samples: vec![],
        exclude_native_after_revalidate: false,
        inspect_calls: AtomicUsize::new(0),
        fail_if_inspected: true,
        revalidated_native: AtomicBool::new(false),
        rechecked: AtomicBool::new(false),
    };
    let selected = select(&provider, &|| false).unwrap();
    assert_eq!(selected.home, None);
    assert_eq!(selected.report["reason"], "no_eligible_home");
    assert!(selected.report["selected_index"].is_null());
    assert_eq!(selected.report["partial"], false);
    assert_eq!(selected.report["timed_out"], false);
    for index in [0, 1] {
        let candidate = &selected.report["candidates"][index];
        assert_eq!(candidate["assessment"]["reason"], "excluded");
        assert!(candidate["assessment"]["remaining_percent"].is_null());
        assert!(candidate["assessment"]["limiting_window"].is_null());
        assert!(candidate["observed_at"].is_null());
    }
}

#[test]
fn excluded_only_otherwise_eligible_home_returns_no_eligible_home() {
    let provider = ExclusionProvider {
        excluded: vec![true, false],
        samples: vec![(0, usage(5.0, 5.0)), (1, usage(100.0, 20.0))],
        exclude_native_after_revalidate: false,
        inspect_calls: AtomicUsize::new(0),
        fail_if_inspected: false,
        revalidated_native: AtomicBool::new(false),
        rechecked: AtomicBool::new(false),
    };
    let selected = select(&provider, &|| false).unwrap();
    assert_eq!(selected.home, None);
    assert_eq!(selected.report["reason"], "no_eligible_home");
    assert!(selected.report["selected_index"].is_null());
    assert_eq!(selected.report["partial"], false);
    assert_eq!(
        selected.report["candidates"][0]["assessment"]["reason"],
        "excluded"
    );
    assert_eq!(
        selected.report["candidates"][1]["assessment"]["reason"],
        "exhausted"
    );
}

#[test]
fn winner_excluded_during_revalidation_falls_back_to_next_eligible_candidate() {
    // Catches failing, returning the excluded winner, or retaining its observed
    // metadata (including banked_resets) instead of falling back cleanly.
    let mut native_usage = usage(10.0, 10.0);
    native_usage["banked_resets"] = json!(7);
    let provider = ExclusionProvider {
        excluded: vec![false, false],
        samples: vec![(0, native_usage), (1, usage(50.0, 50.0))],
        exclude_native_after_revalidate: true,
        inspect_calls: AtomicUsize::new(0),
        fail_if_inspected: false,
        revalidated_native: AtomicBool::new(false),
        rechecked: AtomicBool::new(false),
    };
    let selected = select(&provider, &|| false).unwrap();
    assert_eq!(selected.home, Some(1));
    assert_eq!(selected.report["reason"], "selected");
    assert_eq!(selected.report["selected_index"], 1);
    assert_eq!(selected.report["partial"], false);
    let excluded = selected.report["candidates"][0].as_object().unwrap();
    assert_eq!(excluded["assessment"]["reason"], "excluded");
    assert_eq!(excluded.get("observed_at"), Some(&Value::Null));
    assert_eq!(excluded.get("banked_resets"), Some(&Value::Null));
    assert_eq!(
        selected.report["candidates"][1]["assessment"]["reason"],
        "eligible"
    );
    assert_eq!(
        selected.report["candidates"][1]["assessment"]["remaining_percent"],
        50.0
    );
}

#[test]
fn only_eligible_winner_excluded_during_revalidation_returns_no_eligible_home() {
    let mut native_usage = usage(10.0, 10.0);
    native_usage["banked_resets"] = json!(4);
    let provider = ExclusionProvider {
        excluded: vec![false, false],
        samples: vec![(0, native_usage), (1, usage(100.0, 50.0))],
        exclude_native_after_revalidate: true,
        inspect_calls: AtomicUsize::new(0),
        fail_if_inspected: false,
        revalidated_native: AtomicBool::new(false),
        rechecked: AtomicBool::new(false),
    };
    let selected = select(&provider, &|| false).unwrap();
    assert_eq!(selected.home, None);
    assert_eq!(selected.report["reason"], "no_eligible_home");
    assert_eq!(
        selected.report.as_object().unwrap().get("selected_index"),
        Some(&Value::Null)
    );
    assert_eq!(selected.report["partial"], false);
    let excluded = selected.report["candidates"][0].as_object().unwrap();
    assert_eq!(excluded["assessment"]["reason"], "excluded");
    assert_eq!(excluded.get("observed_at"), Some(&Value::Null));
    assert_eq!(excluded.get("banked_resets"), Some(&Value::Null));
    assert_eq!(
        selected.report["candidates"][1]["assessment"]["reason"],
        "exhausted"
    );
}

#[test]
fn excluding_unknown_tier_restores_inference_for_remaining_homes() {
    let mut small = usage(10.0, 40.0);
    small["rate_limits"][0]["capacity_tier"] = json!("default_claude_max_5x");
    let mut large = usage(10.0, 80.0);
    large["rate_limits"][0]["capacity_tier"] = json!("default_claude_max_20x");
    let provider = ExclusionProvider {
        excluded: vec![false; 3],
        samples: vec![(0, usage(10.0, 10.0)), (1, small), (2, large)],
        exclude_native_after_revalidate: true,
        inspect_calls: AtomicUsize::new(0),
        fail_if_inspected: false,
        revalidated_native: AtomicBool::new(false),
        rechecked: AtomicBool::new(false),
    };
    let selected = select(&provider, &|| false).unwrap();
    assert_eq!(selected.home, Some(2));
    let candidates = &selected.report["candidates"];
    assert_eq!(candidates[0]["assessment"]["reason"], "excluded");
    assert!(candidates[0]["score"].is_null());
    assert_eq!(candidates[1]["capacity_weight"], 5.0);
    assert_eq!(candidates[2]["capacity_weight"], 20.0);
}
