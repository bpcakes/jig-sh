use super::*;
use std::process::Output;

fn assert_file_budget_check(output: &Output) {
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let payload: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(payload["schema"], "jig.file_budget/report-v1");
    assert_eq!(payload["conclusion"], "failure");
    assert_eq!(payload["exit_status"], 1);
    assert_eq!(payload["report"]["view"], "worktree");
}

fn assert_file_budget_audit(output: &Output, expected_status: i32) {
    assert_eq!(output.status.code(), Some(expected_status));
    let payload: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(payload["conclusion"], "failure");
    assert_eq!(payload["exit_status"], expected_status);
}

fn assert_authored_file_budget(output: &Output) {
    assert_eq!(output.status.code(), Some(1));
    let payload: Value = serde_json::from_slice(&output.stdout).unwrap();
    let target = &payload["run"]["targets"][0];
    assert_eq!(target["conclusion"], "failure");
    assert!(
        target["native_evidence"]["file_budget"]["evaluation_digest"]
            .as_str()
            .is_some_and(|digest| digest.starts_with("sha256:"))
    );
    assert!(
        !output
            .stdout
            .windows(b"engine_pending".len())
            .any(|window| window == b"engine_pending")
    );
}

fn assert_push_file_budget(output: &Output, before: &str) {
    assert_eq!(output.status.code(), Some(1));
    let payload: Value = serde_json::from_slice(&output.stdout).unwrap();
    let evidence = &payload["run"]["targets"][0]["native_evidence"]["file_budget"];
    assert_eq!(evidence["request"]["kind"], "exact_tree");
    assert_eq!(evidence["request"]["requested_oid"], before);
    assert_eq!(evidence["request"]["provenance"], "push_before");
    assert_eq!(evidence["comparison"]["kind"], "exact_tree");
}

#[test]
fn direct_file_budget_json_uses_stable_exits_and_creates_no_durable_state() {
    let repo = tempdir().unwrap();
    write_file_budget_repo(repo.path());
    let before = Command::new("git")
        .current_dir(repo.path())
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    assert!(before.status.success());
    let before = String::from_utf8(before.stdout).unwrap().trim().to_owned();
    fs::write(repo.path().join("src/lib.rs"), "one\ntwo\n").unwrap();
    let state = repo.path().join(".agent/state");
    assert!(!state.exists());

    let check = jig()
        .current_dir(repo.path())
        .args(["file-budget", "check", "--base", "main", "--json"])
        .output()
        .unwrap();
    assert_file_budget_check(&check);

    let audit = jig()
        .current_dir(repo.path())
        .args(["file-budget", "audit", "--json"])
        .output()
        .unwrap();
    assert_file_budget_audit(&audit, 0);

    let strict = jig()
        .current_dir(repo.path())
        .args(["file-budget", "audit", "--strict", "--json"])
        .output()
        .unwrap();
    assert_file_budget_audit(&strict, 1);
    assert!(
        !state.exists(),
        "direct diagnostics must not create run or receipt state"
    );

    let authored = jig()
        .current_dir(repo.path())
        .args(["check", "repo:file-budget", "--json"])
        .output()
        .unwrap();
    assert_authored_file_budget(&authored);

    let push = jig()
        .current_dir(repo.path())
        .args([
            "check",
            "repo:file-budget",
            "--comparison-exact-tree",
            &before,
            "--comparison-provenance",
            "push_before",
            "--json",
        ])
        .output()
        .unwrap();
    assert_push_file_budget(&push, &before);
}

#[test]
fn named_v6_check_uses_aggregate_output_and_exits_unsuccessfully() {
    let repo = tempdir().unwrap();
    write_v6_failing_test_repo(repo.path());

    let output = jig()
        .current_dir(repo.path())
        .args(["check", "test"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Jig check: failed"), "{stdout}");
    assert!(stdout.contains("api:test: failed (exit 7)"), "{stdout}");
}

#[cfg(unix)]
#[test]
fn repository_check_prints_lease_contention_before_the_lease_is_released() {
    let repo = tempdir().unwrap();
    write_v6_failing_test_repo(repo.path());
    fs::create_dir_all(repo.path().join(".agent/.cache")).unwrap();
    let lease = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(repo.path().join(".agent/.cache/repository-execution.lock"))
        .unwrap();
    lease.lock_exclusive().unwrap();
    let stderr_path = repo.path().join("lease-wait.stderr");
    let stderr = File::create(&stderr_path).unwrap();
    let mut child = jig()
        .current_dir(repo.path())
        .args(["check", "api:test"])
        .stdout(Stdio::null())
        .stderr(Stdio::from(stderr))
        .spawn()
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);
    let observed = loop {
        let stderr = fs::read_to_string(&stderr_path).unwrap();
        if stderr.contains("Waiting for another repository execution") {
            break true;
        }
        if let Some(status) = child.try_wait().unwrap() {
            panic!("repository check exited with {status} before reporting lease contention");
        }
        if Instant::now() >= deadline {
            break false;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    if !observed {
        let _ = child.kill();
        let _ = child.wait();
        panic!("lease contention remained buffered while the command was waiting");
    }

    drop(lease);
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(1));
    let stderr = fs::read_to_string(stderr_path).unwrap();
    assert_eq!(
        stderr
            .matches("Waiting for another repository execution")
            .count(),
        1,
        "a final progress flush must not redeliver the wait notice: {stderr}"
    );
}

#[test]
fn external_check_selectors_accept_global_json_and_help_after_the_selector() {
    let repo = tempdir().unwrap();
    write_v6_failing_test_repo(repo.path());

    let json_output = jig()
        .current_dir(repo.path())
        .args(["check", "api:test", "--json"])
        .output()
        .unwrap();
    assert_eq!(json_output.status.code(), Some(1));
    let payload: Value = serde_json::from_slice(&json_output.stdout).unwrap();
    assert_eq!(payload["run"]["conclusion"], "failure");

    for flags in [
        &["--help"][..],
        &["--json", "--help"][..],
        &["--help", "--json"][..],
    ] {
        let help = jig()
            .current_dir(repo.path())
            .args(["check", "api:test"])
            .args(flags)
            .output()
            .unwrap();
        assert!(help.status.success(), "{flags:?}: {help:?}");
        let help = String::from_utf8_lossy(&help.stdout);
        assert!(help.contains("Run configured project checks"), "{help}");
        assert!(!help.contains("unknown check option"), "{help}");
    }
}

#[test]
fn json_mode_wraps_usage_and_pre_output_command_errors() {
    let usage = jig().args(["work", "check", "--json"]).output().unwrap();
    assert_eq!(usage.status.code(), Some(2));
    assert!(usage.stderr.is_empty());
    let usage: Value = serde_json::from_slice(&usage.stdout).unwrap();
    assert_eq!(usage["ok"], false);
    assert_eq!(usage["error"]["kind"], "usage");
    assert_eq!(usage["exit_status"], 2);
    assert!(
        usage["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unrecognized subcommand 'work'"),
        "{usage:#}"
    );

    let repo = tempdir().unwrap();
    let command = jig()
        .current_dir(repo.path())
        .args(["info", "--json"])
        .output()
        .unwrap();
    assert_eq!(command.status.code(), Some(1));
    assert!(command.stderr.is_empty());
    let command: Value = serde_json::from_slice(&command.stdout).unwrap();
    assert_eq!(command["ok"], false);
    assert_eq!(command["error"]["kind"], "command_failed");
    assert_eq!(command["exit_status"], 1);
}

#[test]
fn launcher_handoff_root_is_authoritative_over_cwd_and_environment() {
    let ambient = tempdir().unwrap();
    let authoritative = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let manifest: Value = serde_json::from_slice(
        &std::fs::read(authoritative.join(".agent/jig-contract.json")).unwrap(),
    )
    .unwrap();
    let contract_version = manifest["contract_version"].as_u64().unwrap().to_string();
    let answers: toml::Value =
        toml::from_str(&std::fs::read_to_string(authoritative.join(".jig.toml")).unwrap()).unwrap();
    let repo_name = answers["repo_name"].as_str().unwrap();

    let output = jig()
        .current_dir(ambient.path())
        .env("JIG_REPO_ROOT", ambient.path())
        .arg("--__launcher-contract-version")
        .arg(contract_version)
        .args(["--__launcher-profile", "runtime"])
        .arg("--__launcher-repo-root")
        .arg(&authoritative)
        .args(["info", "--json"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("ignored JIG_REPO_ROOT")
            && stderr.contains("generated launcher root")
            && stderr.contains("is authoritative"),
        "expected authoritative-root warning, got:\n{stderr}"
    );
    let output: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output["repo"]["name"], repo_name);
}

#[test]
fn removed_dashboard_commands_report_json_usage_errors() {
    for args in [
        vec!["--json", "status"],
        vec!["status", "--tui", "--json"],
        vec!["--json", "ui"],
        vec!["ui", "--refresh-seconds", "5", "--json"],
    ] {
        let output = jig().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stderr.is_empty());
        let output: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output["ok"], false);
        assert_eq!(output["error"]["kind"], "usage");
        assert_eq!(output["exit_status"], 2);
    }
}

#[test]
fn foreground_run_json_failure_and_human_explain_use_run_output() {
    let repo = tempdir().unwrap();
    write_v6_failing_test_repo(repo.path());
    let preview = jig()
        .current_dir(repo.path())
        .args(["run", "api:test", "--explain"])
        .output()
        .unwrap();
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    assert!(String::from_utf8_lossy(&preview.stdout).contains("Run plan:"));
    assert!(!repo.path().join(".agent/state/runs.jsonl").exists());
    let explained = jig()
        .current_dir(repo.path())
        .args(["run", "api:test", "--explain", "--json"])
        .output()
        .unwrap();
    assert!(explained.status.success());
    let explained: Value = serde_json::from_slice(&explained.stdout).unwrap();
    assert_eq!(explained["command"], "run plan");
    assert_eq!(explained["executed"], false);

    let result = jig()
        .current_dir(repo.path())
        .args(["run", "api:test", "--json"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    let output: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(output["command"], "run");
    assert_eq!(output["ok"], false);
    assert_eq!(output["run"]["conclusion"], "failure");
    assert_eq!(output["run"]["targets"][0]["exit_code"], 7);
    assert!(output["run"]["targets"][0]["receipt_id"].is_null());
    assert!(!repo.path().join(".agent/state/receipts.jsonl").exists());
}

#[test]
fn status_run_inspects_a_failed_check() {
    let repo = tempdir().unwrap();
    write_v6_failing_test_repo(repo.path());
    let check = jig()
        .current_dir(repo.path())
        .args(["check", "api:test", "--json"])
        .output()
        .unwrap();
    assert_eq!(check.status.code(), Some(1));
    let check: Value = serde_json::from_slice(&check.stdout).unwrap();
    let run_id = check["run"]["run_id"].as_str().unwrap();

    let status = jig()
        .current_dir(repo.path())
        .args(["status", "run", run_id, "--json"])
        .output()
        .unwrap();
    assert!(status.status.success(), "{status:?}");
    let status: Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(status["command"], "status run");
    assert_eq!(status["result"], check["run"]);
    assert_eq!(
        status["result"]["targets"][0]["output_tail"]["stderr"],
        "tests failed\n"
    );

    let human = jig()
        .current_dir(repo.path())
        .args(["status", "run", run_id])
        .output()
        .unwrap();
    assert!(human.status.success(), "{human:?}");
    assert!(
        String::from_utf8(human.stdout)
            .unwrap()
            .contains(&format!("Run {run_id}: completed/failure"))
    );
}

#[test]
fn non_vault_targets_do_not_inherit_reserved_vault_passphrase_variables() {
    // The target fails with a distinct status unless both reserved variables
    // are absent, the withheld marker matches the expectation, and an ordinary
    // variable still flows through.
    const COMMAND: &str = r#"[ -z "${JIG_VAULT_PASSPHRASE+x}" ] && [ -z "${JIG_VAULT_NEW_PASSPHRASE+x}" ] || exit 86; [ "${JIG_VAULT_PASSPHRASE_WITHHELD-unset}" = "$JIG_TEST_EXPECTED_MARKER" ] || exit 87; [ "${JIG_TEST_ORDINARY_ENV-}" = preserved ] || exit 88"#;
    const CURRENT: &str = "test-only-reserved-current";
    const NEW: &str = "test-only-reserved-new";

    for (reserved, expected_marker) in [(true, "1"), (false, "unset")] {
        for args in [
            ["check", "api:test", "--json"],
            ["run", "api:test", "--json"],
        ] {
            // A fresh repository keeps every case from reusing a receipt.
            let repo = tempdir().unwrap();
            write_v6_command_test_repo(repo.path(), COMMAND);
            let mut command = jig();
            command
                .current_dir(repo.path())
                .args(args)
                .env_remove("JIG_VAULT_PASSPHRASE")
                .env_remove("JIG_VAULT_NEW_PASSPHRASE")
                .env_remove("JIG_VAULT_PASSPHRASE_WITHHELD")
                .env("JIG_TEST_EXPECTED_MARKER", expected_marker)
                .env("JIG_TEST_ORDINARY_ENV", "preserved");
            if reserved {
                command
                    .env("JIG_VAULT_PASSPHRASE", CURRENT)
                    .env("JIG_VAULT_NEW_PASSPHRASE", NEW);
            }

            let output = command.output().unwrap();

            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let label =
                format!("{args:?} reserved={reserved}\nstdout:\n{stdout}\nstderr:\n{stderr}");
            assert!(output.status.success(), "{label}");
            let payload: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(payload["run"]["conclusion"], "success", "{label}");
            assert_eq!(payload["run"]["targets"][0]["exit_code"], 0, "{label}");
            for value in [CURRENT, NEW] {
                assert!(!stdout.contains(value), "{label}");
                assert!(!stderr.contains(value), "{label}");
            }
        }
    }
}

#[test]
fn foreground_run_inventory_is_ready_on_v6_and_v7() {
    for version in [6, 7] {
        let temp = tempdir().unwrap();
        write_v6_failing_test_repo(temp.path());
        let path = temp.path().join(".agent/jig-contract.json");
        let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        manifest["contract_version"] = json!(version);
        fs::write(path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let output = jig()
            .current_dir(temp.path())
            .args(["info", "--commands", "--json"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        let run = value["commands"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == "run")
            .unwrap();
        assert_eq!(run["status"], "ready");
        assert!(run["reason_code"].is_null());
    }
}

#[test]
fn removed_mcp_command_reports_a_structured_usage_error() {
    let output = jig().args(["--json", "mcp"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stderr.is_empty());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["kind"], "usage");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unrecognized subcommand 'mcp'")
    );
}
