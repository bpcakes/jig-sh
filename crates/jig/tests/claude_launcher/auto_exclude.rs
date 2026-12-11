use std::fs;
use std::os::unix::fs::symlink;

use serde_json::Value;

use super::{executable, jig, report, support};

fn assert_explicit_null(object: &Value, key: &str) {
    assert_eq!(
        object.as_object().unwrap().get(key),
        Some(&Value::Null),
        "expected explicit null key {key:?} in {object}"
    );
}

#[test]
fn claude_homes_show_excluded_homes() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".claude-reserved")).unwrap();
    fs::create_dir(root.join(".claude-work")).unwrap();
    fs::write(root.join(".claude-reserved/.jig-no-auto"), "").unwrap();

    let plain = report(
        jig(root)
            .args(["claude", "homes", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(plain["outcome"], "complete");
    assert_eq!(plain["warnings"], serde_json::json!([]));
    let homes = plain["homes"].as_array().unwrap();
    assert_eq!(homes.len(), 3);
    assert_eq!(homes[0]["name"], "claude");
    assert_eq!(homes[0]["auto_excluded"], false);
    assert_eq!(homes[1]["name"], "claude-reserved");
    assert_eq!(homes[1]["auto_excluded"], true);
    assert_eq!(homes[2]["name"], "claude-work");
    assert_eq!(homes[2]["auto_excluded"], false);

    let human = jig(root).args(["claude", "homes"]).output().unwrap();
    assert!(human.status.success());
    let text = String::from_utf8(human.stdout).unwrap();
    let reserved_line = text
        .lines()
        .find(|line| line.contains("claude-reserved"))
        .unwrap();
    assert!(
        reserved_line.contains("[excluded from --auto]"),
        "{reserved_line}"
    );
    let work_line = text
        .lines()
        .find(|line| line.contains("claude-work"))
        .unwrap();
    assert!(!work_line.contains("[excluded from --auto]"), "{work_line}");
}

#[test]
fn claude_homes_usage_report_still_inspects_excluded_homes() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".claude-reserved")).unwrap();
    fs::create_dir(root.join(".claude-work")).unwrap();
    fs::write(root.join(".claude-reserved/.jig-no-auto"), "").unwrap();

    let usage_json = report(
        jig(root)
            .args(["claude", "homes", "--usage", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(usage_json["usage_included"], true);
    let reserved_usage = &usage_json["homes"][1];
    assert_eq!(reserved_usage["name"], "claude-reserved");
    assert_eq!(reserved_usage["auto_excluded"], true);
    // Catches skipping excluded homes during `homes --usage` inspection.
    assert_eq!(reserved_usage["status"], "unknown");
    assert_eq!(reserved_usage["rate_limits"], serde_json::json!([]));
    assert!(
        reserved_usage["inspection_error"]
            .as_str()
            .unwrap()
            .contains("CLAUDE_CODE_OAUTH_TOKEN"),
        "{reserved_usage}"
    );
    assert_explicit_null(reserved_usage, "account");
    assert_explicit_null(reserved_usage, "usage_error");
    assert_eq!(usage_json["homes"][2]["auto_excluded"], false);

    let usage_human = jig(root)
        .args(["claude", "homes", "--usage"])
        .output()
        .unwrap();
    assert!(usage_human.status.success());
    let usage_text = String::from_utf8(usage_human.stdout).unwrap();
    let usage_lines = usage_text.lines().collect::<Vec<_>>();
    let reserved_pos = usage_lines
        .iter()
        .position(|line| line.contains("claude-reserved"))
        .unwrap();
    assert!(
        usage_lines[reserved_pos].contains("[excluded from --auto]"),
        "{usage_text}"
    );
    assert!(
        usage_lines
            .get(reserved_pos + 1)
            .is_some_and(|line| line.contains("Usage unavailable:")),
        "{usage_text}"
    );
}

#[test]
fn auto_launch_fails_with_excluded_reason_when_only_excluded_homes_exist() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".claude")).unwrap();
    fs::write(root.join(".claude/.jig-no-auto"), "").unwrap();

    // Uses jig(root) (which sets CLAUDE_CODE_OAUTH_TOKEN) so regressions never
    // consult the host macOS Keychain; zero-probe guarantees are proven in
    // jig-agents unit tests.
    let single = jig(root)
        .args(["claude", "launch", "--auto", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert_eq!(single.status.code(), Some(1));
    assert!(single.stderr.is_empty());
    let body: Value = serde_json::from_slice(&single.stdout).unwrap();
    assert_eq!(body["ok"], false);
    assert_eq!(body["error"]["kind"], "no_eligible_home");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("the only discovered home is excluded from --auto"),
        "{body}"
    );
    assert_eq!(body["selection"]["reason"], "no_eligible_home");
    assert_explicit_null(&body["selection"], "selected_index");
    assert_eq!(body["selection"]["partial"], false);
    let candidate = &body["selection"]["candidates"][0];
    assert_eq!(candidate["assessment"]["reason"], "excluded");
    assert_explicit_null(candidate, "observed_at");
    assert_explicit_null(candidate, "banked_resets");
    assert_explicit_null(&candidate["assessment"], "remaining_percent");
    assert_explicit_null(&candidate["assessment"], "limiting_window");

    // Real --auto launch must fail without executing Claude (catches launching an excluded home).
    let launched_marker = root.join("launched");
    let stub = executable(
        root.join("claude-stub"),
        "#!/bin/sh\ntouch \"$JIG_TEST_MARKER\"\n",
    );
    let real_launch = jig(root)
        .args(["claude", "launch", "--auto"])
        .env("JIG_CLAUDE_BIN", &stub)
        .env("JIG_TEST_MARKER", &launched_marker)
        .output()
        .unwrap();
    assert_eq!(real_launch.status.code(), Some(1));
    assert!(real_launch.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&real_launch.stderr)
            .contains("the only discovered home is excluded from --auto")
    );
    assert!(!launched_marker.exists());

    // Setting CLAUDE_CONFIG_DIR to ~/.claude emits two launch modes for the same
    // directory; the message must still report one excluded home, not two.
    let dual_mode = jig(root)
        .env("CLAUDE_CONFIG_DIR", root.join(".claude"))
        .args(["claude", "launch", "--auto", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert_eq!(dual_mode.status.code(), Some(1));
    let dual_body: Value = serde_json::from_slice(&dual_mode.stdout).unwrap();
    assert_eq!(
        dual_body["selection"]["candidates"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(
        dual_body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("the only discovered home is excluded from --auto"),
        "{dual_body}"
    );
}

#[test]
fn auto_launch_reports_plural_count_when_multiple_excluded_homes_exist() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".claude")).unwrap();
    fs::write(root.join(".claude/.jig-no-auto"), "").unwrap();
    fs::create_dir(root.join(".claude-reserved")).unwrap();
    fs::write(root.join(".claude-reserved/.jig-no-auto"), "").unwrap();

    let multi = jig(root)
        .args(["claude", "launch", "--auto", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert_eq!(multi.status.code(), Some(1));
    let body: Value = serde_json::from_slice(&multi.stdout).unwrap();
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("all 2 discovered homes are excluded from --auto"),
        "{body}"
    );
    let candidates = body["selection"]["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 2);
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate["assessment"]["reason"] == "excluded")
    );
}

#[test]
fn auto_launch_reports_excluded_candidate_alongside_ineligible_homes() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".claude-reserved")).unwrap();
    fs::write(root.join(".claude-reserved/.jig-no-auto"), "").unwrap();
    fs::create_dir(root.join(".claude-work")).unwrap();

    // jig() sets CLAUDE_CODE_OAUTH_TOKEN so non-excluded homes fail inspection
    // without touching the host Keychain; the excluded home must still report
    // reason "excluded" rather than "inspection_error".
    let output = jig(root)
        .args(["claude", "launch", "--auto", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let body: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(body["ok"], false);
    assert_eq!(body["error"]["kind"], "no_eligible_home");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("(1 home excluded from --auto)"),
        "{body}"
    );
    let candidates = body["selection"]["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 3);
    assert_eq!(candidates[0]["assessment"]["reason"], "inspection_error");
    assert_eq!(candidates[1]["name"], "claude-reserved");
    assert_eq!(candidates[1]["assessment"]["reason"], "excluded");
    assert_explicit_null(&candidates[1], "observed_at");
    assert_explicit_null(&candidates[1]["assessment"], "remaining_percent");
    assert_explicit_null(&candidates[1]["assessment"], "limiting_window");
    assert_eq!(candidates[2]["name"], "claude-work");
    assert_eq!(candidates[2]["assessment"]["reason"], "inspection_error");
}

#[test]
fn explicit_home_argument_and_resume_still_launch_excluded_home() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let reserved = root.join(".claude-reserved");
    fs::create_dir(&reserved).unwrap();
    fs::write(reserved.join(".jig-no-auto"), "").unwrap();
    fs::create_dir(root.join(".claude")).unwrap();
    fs::write(root.join(".claude/.jig-no-auto"), "").unwrap();

    let stub = executable(
        root.join("claude-stub"),
        "#!/bin/sh\nprintf '%s\\n' \"${CLAUDE_CONFIG_DIR-unset}\"\n",
    );

    let dry_run = report(
        jig(root)
            .args(["claude", "launch", "reserved", "--dry-run", "--json"])
            .output()
            .unwrap(),
    );
    let canonical_reserved = reserved.canonicalize().unwrap();
    assert_eq!(dry_run["home"], canonical_reserved.to_str().unwrap());
    assert_eq!(dry_run["config_dir"], canonical_reserved.to_str().unwrap());

    let explicit = jig(root)
        .args(["claude", "launch", "reserved"])
        .env("JIG_CLAUDE_BIN", &stub)
        .output()
        .unwrap();
    assert!(explicit.status.success());
    assert_eq!(
        String::from_utf8(explicit.stdout).unwrap().trim(),
        canonical_reserved.to_str().unwrap()
    );

    let default_launch = jig(root)
        .args(["claude", "launch", "default"])
        .env("JIG_CLAUDE_BIN", &stub)
        .output()
        .unwrap();
    assert!(default_launch.status.success());
    assert_eq!(
        String::from_utf8(default_launch.stdout).unwrap().trim(),
        "unset"
    );

    // Session resume must still find transcripts stored inside an excluded home.
    let session_id = "2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f";
    fs::create_dir_all(reserved.join("projects/example-project")).unwrap();
    fs::write(
        reserved.join(format!("projects/example-project/{session_id}.jsonl")),
        "{}\n",
    )
    .unwrap();
    let resume = report(
        jig(root)
            .args(["claude", "resume", session_id, "--dry-run", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(resume["home"], canonical_reserved.to_str().unwrap());
}

#[test]
fn non_regular_auto_exclude_marker_fails_closed_with_warning_in_cli() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".claude")).unwrap();
    fs::write(root.join(".claude/.jig-no-auto"), "").unwrap();
    fs::create_dir_all(root.join(".claude-dir/.jig-no-auto")).unwrap();
    fs::create_dir(root.join(".claude-link")).unwrap();
    symlink(
        root.join("missing-target"),
        root.join(".claude-link/.jig-no-auto"),
    )
    .unwrap();

    let homes = report(
        jig(root)
            .args(["claude", "homes", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(homes["outcome"], "partial");
    assert_eq!(homes["warnings"].as_array().unwrap().len(), 2);
    assert!(
        homes["homes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|home| home["auto_excluded"] == true)
    );

    let auto = jig(root)
        .args(["claude", "launch", "--auto", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert_eq!(auto.status.code(), Some(1));
    let body: Value = serde_json::from_slice(&auto.stdout).unwrap();
    assert_eq!(body["selection"]["partial"], true);
    assert_eq!(body["selection"]["warnings"].as_array().unwrap().len(), 2);
    assert!(
        body["selection"]["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .all(|candidate| candidate["assessment"]["reason"] == "excluded")
    );

    // Human --auto --dry-run failure must also surface the malformed-marker warnings.
    let human = jig(root)
        .args(["claude", "launch", "--auto", "--dry-run"])
        .output()
        .unwrap();
    assert_eq!(human.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&human.stderr);
    assert!(
        stderr.contains("Warning: Claude auto-exclusion marker is not a regular file"),
        "{stderr}"
    );
}
