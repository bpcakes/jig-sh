use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use serde_json::{Value, json};

use crate::agent_provider::{
    AgentProvider, Discovery, HomeInspection, InspectionMode, Metadata, PreparedLaunch,
};
use crate::claude::provider::{Claude, discover_with_inspection};
use crate::claude::usage::Inspection;
use crate::claude::{Home, discover_homes_in, validate_home};

mod usage_server;
use usage_server::{spawn_responses, spawn_usage_server};

struct FileUsageInspection {
    inner: Inspection,
    usage_url: String,
    loaded_credentials: Arc<Mutex<Vec<PathBuf>>>,
}

impl HomeInspection for FileUsageInspection {
    fn inspect(
        &self,
        emit: &mut dyn FnMut(usize, Value) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        self.inner.inspect_with_file_credentials(
            None,
            &self.usage_url,
            |_| {},
            &mut |i, details, _| emit(i, details),
            cancelled,
        )
    }

    fn inspect_selected(
        &self,
        indices: &[usize],
        emit: &mut dyn FnMut(usize, Value, crate::agent_provider::Retry) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        self.inner.inspect_with_file_credentials(
            Some(indices),
            &self.usage_url,
            |home| {
                self.loaded_credentials
                    .lock()
                    .unwrap()
                    .push(home.path.clone())
            },
            emit,
            cancelled,
        )
    }
}

struct LocalClaudeProvider {
    root: PathBuf,
    current: PathBuf,
    current_is_default: bool,
    usage_url: String,
    loaded_credentials: Arc<Mutex<Vec<PathBuf>>>,
}

impl AgentProvider for LocalClaudeProvider {
    type Home = Home;
    const METADATA: Metadata = Claude::METADATA;

    fn resolve(&self, input: &Path) -> Result<Self::Home> {
        validate_home(input)
    }

    fn discover(&self, mode: InspectionMode) -> Result<Discovery<Self::Home>> {
        let homes = discover_homes_in(&self.root, self.current.clone(), self.current_is_default);
        let (choices, warnings, inner) = discover_with_inspection(homes, mode);
        Ok(Discovery {
            choices,
            warnings,
            inspection: Some(Box::new(FileUsageInspection {
                inner,
                usage_url: self.usage_url.clone(),
                loaded_credentials: self.loaded_credentials.clone(),
            })),
        })
    }

    fn revalidate(&self, home: &Self::Home) -> Result<Self::Home> {
        Claude.revalidate(home)
    }

    fn is_auto_excluded(&self, home: &Self::Home) -> bool {
        Claude.is_auto_excluded(home)
    }

    fn prepare(&self, home: &Self::Home, args: &[OsString]) -> Result<PreparedLaunch> {
        Claude.prepare(home, args)
    }

    fn homes_report(
        &self,
        _: bool,
        _: &(dyn Fn() -> bool + Sync),
        _: &mut dyn FnMut(usize, usize),
    ) -> Result<Value> {
        panic!("not used in selection test")
    }
}

fn write_credentials(dir: &Path, token: &str) {
    fs::write(
        dir.join(".credentials.json"),
        format!(r#"{{"claudeAiOauth":{{"accessToken":"{token}","subscriptionType":"max","scopes":["user:profile"]}}}}"#),
    )
    .unwrap();
}

fn setup_reserved_and_worker_homes(root: &Path) {
    for name in [".claude", ".claude-reserved", ".claude-worker"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    fs::write(root.join(".claude/.jig-no-auto"), "").unwrap();
    fs::write(root.join(".claude-reserved/.jig-no-auto"), "").unwrap();
    write_credentials(&root.join(".claude-reserved"), "reserved-token");
    write_credentials(&root.join(".claude-worker"), "worker-token");
}

#[test]
fn claude_auto_selection_skips_excluded_home_with_real_usage_endpoint() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup_reserved_and_worker_homes(root);

    let reset = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
    let worker_body = json!({
        "five_hour": {"utilization": 55.0, "resets_at": reset},
        "seven_day": {"utilization": 20.0, "resets_at": reset},
    })
    .to_string();

    let server = spawn_usage_server(vec![("worker-token", worker_body)], |_| {});
    let loaded = Arc::new(Mutex::new(Vec::new()));
    let provider = LocalClaudeProvider {
        root: root.to_path_buf(),
        current: root.join(".claude"),
        current_is_default: true,
        usage_url: server.url.clone(),
        loaded_credentials: loaded.clone(),
    };

    let selected = crate::selection::select(&provider, &|| false).unwrap();
    let requests = server.finish();

    assert_eq!(
        *loaded.lock().unwrap(),
        vec![root.join(".claude-worker")],
        "excluded homes must skip credential loading during --auto"
    );

    assert_eq!(requests.len(), 1);
    assert!(requests[0].contains("worker-token"), "{requests:?}");
    assert!(
        !requests.iter().any(|req| req.contains("reserved-token")),
        "excluded home credentials must not be sent during --auto"
    );

    let chosen_home = selected.home.expect("worker home must be selected");
    assert_eq!(
        chosen_home.path,
        fs::canonicalize(root.join(".claude-worker")).unwrap()
    );
    assert!(!chosen_home.default_config);
    assert_eq!(selected.report["reason"], "selected");
    assert_eq!(selected.report["selected_index"], 2);
    assert_eq!(selected.report["partial"], false);

    let candidates = selected.report["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 3);
    assert_eq!(candidates[0]["assessment"]["reason"], "excluded");
    assert!(candidates[0]["observed_at"].is_null());
    assert_eq!(candidates[1]["name"], "claude-reserved");
    assert_eq!(candidates[1]["assessment"]["reason"], "excluded");
    assert!(candidates[1]["observed_at"].is_null());
    assert!(
        candidates[1]["details"]
            .as_array()
            .unwrap()
            .contains(&json!(["Auto selection", "Excluded (.jig-no-auto)"]))
    );
    assert_eq!(candidates[2]["name"], "claude-worker");
    assert_eq!(candidates[2]["assessment"]["reason"], "eligible");
    assert_eq!(candidates[2]["assessment"]["remaining_percent"], 45.0);
}

#[test]
fn claude_auto_selection_does_not_fall_back_to_excluded_home_when_others_are_exhausted() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup_reserved_and_worker_homes(root);

    let reset = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
    let exhausted_body = json!({
        "five_hour": {"utilization": 100.0, "resets_at": reset},
        "seven_day": {"utilization": 20.0, "resets_at": reset},
    })
    .to_string();
    let server = spawn_usage_server(vec![("worker-token", exhausted_body)], |_| {});
    let provider = LocalClaudeProvider {
        root: root.to_path_buf(),
        current: root.join(".claude"),
        current_is_default: true,
        usage_url: server.url.clone(),
        loaded_credentials: Arc::new(Mutex::new(Vec::new())),
    };
    let none = crate::selection::select(&provider, &|| false).unwrap();
    let requests = server.finish();
    assert_eq!(requests.len(), 1);
    assert!(none.home.is_none());
    assert_eq!(none.report["reason"], "no_eligible_home");
    assert_eq!(none.report["partial"], false);
    assert_eq!(
        none.report["candidates"][1]["assessment"]["reason"],
        "excluded"
    );
    assert_eq!(
        none.report["candidates"][2]["assessment"]["reason"],
        "exhausted"
    );

    // Explicit resolution still opens the excluded home.
    let explicit = validate_home(&root.join(".claude-reserved")).unwrap();
    assert_eq!(
        explicit.path,
        fs::canonicalize(root.join(".claude-reserved")).unwrap()
    );
}

#[test]
fn claude_auto_selection_rechecks_markers_created_mid_inspection() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for name in [".claude", ".claude-alpha", ".claude-beta", ".claude-gamma"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    fs::write(root.join(".claude/.jig-no-auto"), "").unwrap();
    write_credentials(&root.join(".claude-alpha"), "alpha-token");
    write_credentials(&root.join(".claude-beta"), "beta-token");
    write_credentials(&root.join(".claude-gamma"), "gamma-token");

    let reset = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
    let alpha_body = json!({
        "five_hour": {"utilization": 10.0, "resets_at": reset},
    })
    .to_string();
    let beta_body = json!({
        "five_hour": {"utilization": 50.0, "resets_at": reset},
    })
    .to_string();
    let gamma_body = json!({
        "five_hour": {"utilization": 5.0, "resets_at": reset},
    })
    .to_string();

    // While alpha's usage request is in flight, mark BOTH alpha (already probed,
    // higher headroom) and gamma (queued next) as excluded. Production rechecks
    // must skip probing gamma, reclassify both as excluded, and fall back to beta.
    let alpha_marker = root.join(".claude-alpha/.jig-no-auto");
    let gamma_marker = root.join(".claude-gamma/.jig-no-auto");
    let server = spawn_usage_server(
        vec![
            ("alpha-token", alpha_body),
            ("beta-token", beta_body),
            ("gamma-token", gamma_body),
        ],
        move |auth| {
            if auth.contains("alpha-token") {
                fs::write(&alpha_marker, "").unwrap();
                fs::write(&gamma_marker, "").unwrap();
            }
        },
    );
    let loaded = Arc::new(Mutex::new(Vec::new()));
    let provider = LocalClaudeProvider {
        root: root.to_path_buf(),
        current: root.join(".claude"),
        current_is_default: true,
        usage_url: server.url.clone(),
        loaded_credentials: loaded.clone(),
    };

    let selected = crate::selection::select(&provider, &|| false).unwrap();
    let requests = server.finish();

    // Proves gamma was skipped before credential loading, not merely before HTTP.
    assert_eq!(
        *loaded.lock().unwrap(),
        vec![root.join(".claude-alpha"), root.join(".claude-beta")],
        "home marked before its turn must skip credential loading"
    );
    assert_eq!(requests.len(), 2, "{requests:?}");
    assert!(
        !requests.iter().any(|req| req.contains("gamma-token")),
        "home marked before its probe must not be queried over HTTP: {requests:?}"
    );
    let chosen = selected.home.expect("must fall back to unmarked beta home");
    assert_eq!(
        chosen.path,
        fs::canonicalize(root.join(".claude-beta")).unwrap()
    );
    assert_eq!(selected.report["selected_index"], 2);
    assert_eq!(selected.report["partial"], false);
    assert_eq!(
        selected.report["candidates"][1]["assessment"]["reason"],
        "excluded"
    );
    assert!(selected.report["candidates"][1]["observed_at"].is_null());
    assert_eq!(
        selected.report["candidates"][2]["assessment"]["reason"],
        "eligible"
    );
    assert_eq!(
        selected.report["candidates"][3]["assessment"]["reason"],
        "excluded"
    );
    assert!(selected.report["candidates"][3]["observed_at"].is_null());
}

#[test]
fn interactive_discovery_still_inspects_excluded_homes_for_picker_display() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".claude-reserved")).unwrap();
    fs::write(root.join(".claude-reserved/.jig-no-auto"), "").unwrap();
    write_credentials(&root.join(".claude-reserved"), "reserved-token");

    let future = chrono::Utc::now() + chrono::Duration::hours(2);
    let body = json!({
        "five_hour": {"utilization": 15.0, "resets_at": future.to_rfc3339()},
    })
    .to_string();
    let server = spawn_usage_server(vec![("reserved-token", body)], |_| {});

    let homes = discover_homes_in(root, root.join(".claude"), true);
    let (choices, warnings, inspection) =
        discover_with_inspection(homes, InspectionMode::Interactive);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(choices.len(), 2);
    assert!(!choices[0].auto_excluded);
    assert!(choices[1].auto_excluded);

    let mut emitted = Vec::new();
    inspection
        .inspect_with_file_credentials(
            None,
            &server.url,
            |_| {},
            &mut |index, details, _| {
                emitted.push((index, details));
                Ok(())
            },
            &|| false,
        )
        .unwrap();
    let requests = server.finish();

    assert_eq!(requests.len(), 1);
    let reserved_update = emitted
        .iter()
        .find(|(index, _)| *index == 1)
        .expect("interactive picker must still receive usage for excluded homes");
    assert_eq!(
        reserved_update.1["rate_limits"][0]["primary"]["used_percent"],
        15.0
    );
}

#[test]
fn retry_only_transient_claude_homes_and_retain_other_observations() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup_reserved_and_worker_homes(root);
    for name in ["expired", "denied", "limited", "malformed", "exhausted"] {
        let home = root.join(format!(".claude-{name}"));
        fs::create_dir(&home).unwrap();
        write_credentials(&home, name);
    }
    let mut first = true;
    let server = spawn_responses(move |auth| {
        if auth.contains("worker-token") {
            if std::mem::take(&mut first) {
                return (503, String::new());
            }
            return (200, r#"{"seven_day":{"utilization":25}}"#.into());
        }
        if auth.contains("exhausted") {
            return (200, r#"{"seven_day":{"utilization":100}}"#.into());
        }
        let status = if auth.contains("expired") {
            401
        } else if auth.contains("denied") {
            403
        } else if auth.contains("limited") {
            429
        } else {
            200
        };
        (status, String::new())
    });
    let provider = LocalClaudeProvider {
        root: root.to_path_buf(),
        current: root.join(".claude"),
        current_is_default: true,
        usage_url: server.url.clone(),
        loaded_credentials: Arc::default(),
    };
    let choice = crate::selection::select(&provider, &|| false).unwrap();
    let requests = server.finish();
    assert_eq!(choice.report["inspection_attempts"], 2);
    assert!(choice.home.unwrap().path.ends_with(".claude-worker"));
    assert_eq!(requests.len(), 7);
    for name in ["expired", "denied", "limited", "malformed", "exhausted"] {
        assert_eq!(requests.iter().filter(|r| r.contains(name)).count(), 1);
    }
    assert_eq!(provider.loaded_credentials.lock().unwrap().len(), 7);
    let candidates = choice.report["candidates"].as_array().unwrap();
    assert!(
        candidates
            .iter()
            .any(|c| c["assessment"]["reason"] == "exhausted")
    );
    assert_eq!(
        candidates
            .iter()
            .filter(|c| c["assessment"]["reason"] == "usage_unavailable")
            .count(),
        4
    );
}

#[test]
fn weekly_only_claude_home_wins_a_tie_even_with_less_weekly_balance() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup_reserved_and_worker_homes(root);
    let capped = root.join(".claude-capped");
    fs::create_dir(&capped).unwrap();
    write_credentials(&capped, "capped-token");
    // 1.25% / 5h and 42% / 168h both yield 0.25 percentage points per hour.
    let server = spawn_usage_server(
        vec![
            (
                "capped-token",
                json!({"five_hour":{"utilization":98.75},"seven_day":{"utilization":20}})
                    .to_string(),
            ),
            (
                "worker-token",
                json!({"seven_day":{"utilization":58}}).to_string(),
            ),
        ],
        |_| {},
    );
    let provider = LocalClaudeProvider {
        root: root.to_path_buf(),
        current: root.join(".claude"),
        current_is_default: true,
        usage_url: server.url.clone(),
        loaded_credentials: Arc::default(),
    };
    let selected = crate::selection::select(&provider, &|| false).unwrap();
    assert_eq!(server.finish().len(), 2);
    assert!(selected.home.unwrap().path.ends_with(".claude-worker"));
    let candidates = selected.report["candidates"].as_array().unwrap();
    for candidate in candidates
        .iter()
        .filter(|row| row["assessment"]["reason"] == "eligible")
    {
        assert_eq!(candidate["score"], 0.25);
    }
}
