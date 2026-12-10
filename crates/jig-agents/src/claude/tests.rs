use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use serde_json::{Value, json};

use super::provider::{Claude, discover_with_inspection};
use super::usage::Inspection;
use super::{Home, discover_homes_in, inspect_auto_exclude, validate_home};
use crate::agent_provider::{
    AgentProvider, Discovery, HomeInspection, InspectionMode, Metadata, PreparedLaunch,
};

struct FileUsageInspection {
    inner: Inspection,
    usage_url: String,
}

impl HomeInspection for FileUsageInspection {
    fn inspect(
        &self,
        emit: &mut dyn FnMut(usize, Value) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        self.inner
            .inspect_with_file_credentials(&self.usage_url, emit, cancelled)
    }
}

struct LocalClaudeProvider {
    root: PathBuf,
    current: PathBuf,
    current_is_default: bool,
    usage_url: String,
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

fn spawn_usage_server(
    responses: Vec<(&'static str, String)>,
) -> (String, Arc<Mutex<Vec<String>>>, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_thread = seen.clone();
    let expected_requests = responses.len();
    let handle = std::thread::spawn(move || {
        for _ in 0..expected_requests {
            let (mut stream, _) = listener.accept().unwrap();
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
    });
    (url, seen, handle)
}

#[test]
fn auto_exclude_marker_marks_homes_and_deduplicates_symlink_aliases() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for name in [".claude", ".claude-reserved", ".claude-worker"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    fs::write(root.join(".claude-reserved/.jig-no-auto"), "").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join(".claude-reserved"), root.join(".claude-a-alias"))
        .unwrap();

    let homes = discover_homes_in(root, root.join(".claude"), true);
    assert!(homes.warnings.is_empty(), "{:?}", homes.warnings);
    let report = homes.report();
    assert_eq!(report["outcome"], "complete");
    let entries = report["homes"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["name"], "claude");
    assert_eq!(entries[0]["auto_excluded"], false);
    let reserved = entries
        .iter()
        .find(|entry| entry["auto_excluded"] == true)
        .expect("reserved home or its symlink alias must be marked auto_excluded");
    assert_eq!(
        fs::canonicalize(reserved["path"].as_str().unwrap()).unwrap(),
        fs::canonicalize(root.join(".claude-reserved")).unwrap()
    );
    let worker = entries
        .iter()
        .find(|entry| entry["name"] == "claude-worker")
        .unwrap();
    assert_eq!(worker["auto_excluded"], false);

    // Dual-mode default home (native + explicit CLAUDE_CONFIG_DIR=~/.claude)
    // shares the same exclusion state without duplicating marker checks.
    fs::write(root.join(".claude/.jig-no-auto"), "").unwrap();
    let dual = discover_homes_in(root, root.join(".claude"), false);
    assert!(dual.warnings.is_empty(), "{:?}", dual.warnings);
    let dual_report = dual.report();
    let dual_defaults = dual_report["homes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["name"] == "claude")
        .collect::<Vec<_>>();
    assert_eq!(dual_defaults.len(), 2);
    assert_eq!(dual_defaults[0]["default_config"], true);
    assert_eq!(dual_defaults[0]["auto_excluded"], true);
    assert_eq!(dual_defaults[1]["default_config"], false);
    assert_eq!(dual_defaults[1]["auto_excluded"], true);
}

#[cfg(unix)]
#[test]
fn non_regular_and_unreadable_auto_exclude_markers_fail_closed_with_warning() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();

    // Native default as a regular file must keep its single existing warning
    // and must not be marked excluded.
    fs::write(root.join(".claude"), "not a directory").unwrap();
    let file_default = discover_homes_in(root, root.join(".claude"), true);
    assert_eq!(file_default.warnings.len(), 1);
    assert_eq!(file_default.report()["homes"][0]["auto_excluded"], false);
    fs::remove_file(root.join(".claude")).unwrap();

    // Directory marker fails closed with a warning.
    let dir_home = root.join(".claude-dir");
    fs::create_dir_all(dir_home.join(".jig-no-auto")).unwrap();
    let (excluded, warning) = inspect_auto_exclude(&dir_home);
    assert!(excluded);
    assert!(warning.unwrap().contains("not a regular file"));

    // Symlink marker (both broken and valid target) fails closed with a warning.
    let link_home = root.join(".claude-link");
    fs::create_dir(&link_home).unwrap();
    symlink(root.join("missing-target"), link_home.join(".jig-no-auto")).unwrap();
    let (excluded, warning) = inspect_auto_exclude(&link_home);
    assert!(excluded);
    assert!(warning.unwrap().contains("not a regular file"));

    // Unreadable home directory fails closed with a warning (when not root).
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } != 0 {
        let locked_home = root.join(".claude-locked");
        fs::create_dir(&locked_home).unwrap();
        fs::set_permissions(&locked_home, fs::Permissions::from_mode(0o000)).unwrap();
        let check = inspect_auto_exclude(&locked_home);
        fs::set_permissions(&locked_home, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(check.0);
        assert!(
            check
                .1
                .unwrap()
                .contains("Failed to check Claude auto-exclusion marker")
        );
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

    // Server accepts exactly ONE request (worker-token): proves excluded homes
    // are never probed over HTTP during headless `--auto`.
    let (url, seen, server) = spawn_usage_server(vec![("worker-token", worker_body)]);
    let provider = LocalClaudeProvider {
        root: root.to_path_buf(),
        current: root.join(".claude"),
        current_is_default: true,
        usage_url: url,
    };

    let selected = crate::selection::select(&provider, &|| false).unwrap();
    server.join().unwrap();

    let requests = seen.lock().unwrap();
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
    let (url, seen, server) = spawn_usage_server(vec![("worker-token", exhausted_body)]);
    let provider = LocalClaudeProvider {
        root: root.to_path_buf(),
        current: root.join(".claude"),
        current_is_default: true,
        usage_url: url,
    };
    let none = crate::selection::select(&provider, &|| false).unwrap();
    server.join().unwrap();
    assert_eq!(seen.lock().unwrap().len(), 1);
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
    let (url, seen, server) = spawn_usage_server(vec![("reserved-token", body)]);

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
            &url,
            &mut |index, details| {
                emitted.push((index, details));
                Ok(())
            },
            &|| false,
        )
        .unwrap();
    server.join().unwrap();

    assert_eq!(seen.lock().unwrap().len(), 1);
    let reserved_update = emitted
        .iter()
        .find(|(index, _)| *index == 1)
        .expect("interactive picker must still receive usage for excluded homes");
    assert_eq!(
        reserved_update.1["rate_limits"][0]["primary"]["used_percent"],
        15.0
    );
}
