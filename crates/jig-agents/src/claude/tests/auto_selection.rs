use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use serde_json::{Value, json};

use crate::agent_provider::{
    AgentProvider, Discovery, HomeInspection, InspectionMode, Metadata, PreparedLaunch,
};
use crate::claude::provider::{Claude, discover_with_inspection};
use crate::claude::usage::Inspection;
use crate::claude::{Home, discover_homes_in, validate_home};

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

struct TestUsageServer {
    url: String,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl TestUsageServer {
    fn finish(mut self) -> Vec<String> {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            handle.join().unwrap();
        }
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for TestUsageServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn spawn_usage_server(
    responses: Vec<(&'static str, String)>,
    on_request: impl Fn(&str) + Send + 'static,
) -> TestUsageServer {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_thread = seen.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let handle = std::thread::spawn(move || {
        // Exits promptly when `finish()` or `Drop` sets `stop`, avoiding a
        // wall-clock cutoff that could expire prematurely on a loaded runner.
        while !stop_thread.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(3)))
                        .unwrap();
                    let mut request = Vec::new();
                    let mut byte = [0];
                    while !request.ends_with(b"\r\n\r\n") {
                        stream.read_exact(&mut byte).unwrap();
                        request.push(byte[0]);
                    }
                    let text = String::from_utf8(request).unwrap();
                    let auth = text
                        .lines()
                        .find(|line| line.to_ascii_lowercase().starts_with("authorization:"))
                        .unwrap()
                        .to_owned();
                    seen_thread.lock().unwrap().push(auth.clone());
                    on_request(&auth);
                    let body = responses
                        .iter()
                        .find(|(token, _)| auth.contains(token))
                        .map(|(_, body)| body.as_str())
                        .unwrap_or(r#"{"five_hour":{"utilization":100}}"#);
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(reply.as_bytes());
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("usage server accept failed: {error}"),
            }
        }
    });
    TestUsageServer {
        url,
        seen,
        stop,
        handle: Some(handle),
    }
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
            &server.url,
            |_| {},
            &mut |index, details| {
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
