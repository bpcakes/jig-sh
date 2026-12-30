use super::*;

#[test]
fn burst_shares_unchanged_usage_across_processes_and_previews_do_not_reserve() {
    let root = support::tempdir().unwrap();
    let mut command = codex_fixture(root.path());
    command
        .env("JIG_TEST_TIED_HEADROOM", "1")
        .args(["codex", "launch", "--auto"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let children: Vec<_> = (0..10).map(|_| command.spawn().unwrap()).collect();
    let mut alternate = 0;
    for child in children {
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(37), "{output:?}");
        if String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .ends_with(".codex-example")
        {
            alternate += 1;
        }
    }
    assert_eq!(alternate, 5);
    command.args(["--dry-run", "--json"]);
    for tied in ["1", "1", "0"] {
        let output = command
            .env("JIG_TEST_TIED_HEADROOM", tied)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        for candidate in report["selection"]["candidates"].as_array().unwrap() {
            assert_eq!(
                candidate["recent_launches"],
                if tied == "1" { 5 } else { 0 }
            );
        }
    }
}

#[test]
fn transient_usage_errors_retry_twice_at_most_before_launch() {
    for failures in [1, 2, 3] {
        let root = support::tempdir().unwrap();
        let output = codex_fixture(root.path())
            .env("JIG_TEST_READ_FAILURES", failures.to_string())
            .args(["codex", "launch", "--auto", "--dry-run", "--json"])
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.success(), failures < 3, "{report}");
        let attempts = (failures + 1).min(3);
        assert_eq!(report["selection"]["inspection_attempts"], attempts);
        for name in [".codex", ".codex-example"] {
            let reads = fs::read_to_string(root.path().join(name).join("reads")).unwrap();
            assert_eq!(reads.lines().count(), attempts);
        }
        assert!(!root.path().join(".jig/auto-launch").exists());
    }
}

#[test]
fn configured_home_weights_can_scale_accounts_without_numeric_tiers() {
    let root = support::tempdir().unwrap();
    let state = root.path().join(".jig/auto-launch");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("weights.json"), r#"{"codex":{"codex":2}}"#).unwrap();
    let output = codex_fixture(root.path())
        .args(["codex", "launch", "--auto", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let selection = &report["selection"];
    let chosen = &selection["candidates"][selection["selected_index"].as_u64().unwrap() as usize];
    assert_eq!(chosen["name"], "codex");
    assert_eq!(chosen["capacity_weight"], 2.0);
}

#[test]
fn piped_progress_arrives_while_inspection_is_still_waiting() {
    use std::io::{BufRead, BufReader};

    let root = support::tempdir().unwrap();
    let mut child = codex_fixture(root.path())
        .env("JIG_TEST_WAIT", "1")
        .args(["codex", "launch", "--auto"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
    let header = lines.next().unwrap().unwrap();
    assert!(header.contains("10s inspection budget"), "{header}");
    assert!(lines.next().unwrap().unwrap().contains("attempt 1/3"));
    let waiting = lines.next().unwrap().unwrap();
    assert!(
        waiting.contains("waiting for usage") && waiting.contains("0/2 homes"),
        "{waiting}"
    );
    fs::write(root.path().join("ready"), "").unwrap();
    assert!(
        lines
            .next()
            .unwrap()
            .unwrap()
            .contains("selected codex-example")
    );
    assert_eq!(child.wait().unwrap().code(), Some(37));
}

#[test]
fn real_launch_reports_retries_and_outcome_on_stderr() {
    for failures in [2, 3] {
        let root = support::tempdir().unwrap();
        let output = codex_fixture(root.path())
            .env("JIG_TEST_READ_FAILURES", failures.to_string())
            .args(["codex", "launch", "--auto"])
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(stderr.matches("retrying in").count(), 2, "{stderr}");
        assert!(stderr.contains("attempt 3/3"), "{stderr}");
        if failures == 2 {
            assert!(stderr.contains("selected codex-example"), "{stderr}");
            assert!(stderr.ends_with("child-stderr"));
            assert_eq!(output.status.code(), Some(37));
        } else {
            assert!(stderr.contains("no session started"), "{stderr}");
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
        }
    }
}

#[test]
fn explicit_equal_weights_are_applied_to_the_reported_score_even_for_one_home() {
    let root = support::tempdir().unwrap();
    let state = root.path().join(".jig/auto-launch");
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("weights.json"),
        r#"{"codex":{"codex":2,"codex-example":2}}"#,
    )
    .unwrap();
    let mut command = codex_fixture(root.path());
    command.args(["codex", "launch", "--auto", "--dry-run", "--json"]);
    for count in [2, 1] {
        if count == 1 {
            fs::remove_dir(root.path().join(".codex-example")).unwrap();
        }
        let output = command.output().unwrap();
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        let selection = &report["selection"];
        let rows = selection["candidates"].as_array().unwrap();
        assert_eq!(rows.len(), count);
        let winner = &rows[selection["selected_index"].as_u64().unwrap() as usize];
        for row in rows {
            assert_eq!(row["capacity_weight"], 2.0);
            let rate = row["assessment"]["weekly"]["percentage_points_per_hour"]
                .as_f64()
                .unwrap();
            let score = row["score"].as_f64().unwrap();
            assert!((score - rate * 2.0).abs() < 1e-10);
            assert!(winner["score"].as_f64().unwrap() >= score);
        }
    }
}

fn stalled_stderr() -> (std::os::unix::net::UnixStream, Stdio) {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    let (reader, mut writer) = UnixStream::pair().unwrap();
    writer.set_nonblocking(true).unwrap();
    let error = writer.write_all(&[0; 4096].repeat(1024)).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock);
    writer.set_nonblocking(false).unwrap();
    (reader, Stdio::from(OwnedFd::from(writer)))
}

#[test]
fn cancellation_while_draining_progress_releases_the_reservation() {
    use std::os::unix::process::ExitStatusExt;
    use std::time::{Duration, Instant};

    let root = support::tempdir().unwrap();
    let (reader, stderr) = stalled_stderr();
    let mut child = codex_fixture(root.path())
        .args(["codex", "launch", "--auto"])
        .stdout(Stdio::piped())
        .stderr(stderr)
        .spawn()
        .unwrap();
    let ledger = root.path().join(".jig/auto-launch/recent.json");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ledger.exists() {
        if Instant::now() >= deadline {
            drop(reader);
            let _ = child.wait();
            panic!("automatic launch did not reserve a home");
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    // The full socket holds the progress writer until the bounded drain expires.
    // SAFETY: this PID belongs to our unreaped child.
    assert_eq!(
        unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGTERM) },
        0
    );
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.signal(), Some(libc::SIGTERM));
    assert!(output.stdout.is_empty());
    let remaining: Vec<Value> = serde_json::from_slice(&fs::read(ledger).unwrap()).unwrap();
    assert!(remaining.is_empty());
}

#[test]
fn blocked_stderr_cannot_stall_usage_inspection_or_handoff() {
    use std::time::{Duration, Instant};

    let root = support::tempdir().unwrap();
    let (reader, stderr) = stalled_stderr();
    let mut child = codex_fixture(root.path())
        .env("JIG_TEST_WAIT", "1")
        .args(["codex", "launch", "--auto", "--dry-run"])
        .stdout(Stdio::null())
        .stderr(stderr)
        .spawn()
        .unwrap();
    // Keep the receiver stalled through the first heartbeat.
    std::thread::sleep(Duration::from_millis(2200));
    fs::write(root.path().join("ready"), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "{status}");
            break;
        }
        if Instant::now() >= deadline {
            drop(reader);
            let _ = child.wait();
            panic!("inspection blocked on stderr");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn initialize_retries_only_explicit_temporary_failures() {
    for (status, attempts) in [(503, 2), (429, 1), (403, 1), (400, 1)] {
        let root = support::tempdir().unwrap();
        let output = codex_fixture(root.path())
            .env("JIG_TEST_INIT_STATUS", status.to_string())
            .args(["codex", "launch", "--auto", "--dry-run", "--json"])
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.success(), status == 503, "{report}");
        assert_eq!(report["selection"]["inspection_attempts"], attempts);
        for home in [".codex", ".codex-example"] {
            let reads = fs::read_to_string(root.path().join(home).join("initializations")).unwrap();
            assert_eq!(reads.lines().count(), attempts);
        }
    }
}

#[test]
fn blocked_unsuccessful_json_preview_can_be_terminated() {
    use std::io::Read;
    use std::os::unix::process::ExitStatusExt;
    use std::time::{Duration, Instant};

    let root = support::tempdir().unwrap();
    // Excluded homes produce a report larger than the pipe without any probes.
    for index in 0..180 {
        let dir = if index == 0 {
            ".claude".into()
        } else {
            format!(".claude-example-{index}")
        };
        let home = root.path().join(dir);
        fs::create_dir(&home).unwrap();
        fs::write(home.join(".jig-no-auto"), "").unwrap();
    }
    let mut child = jig(root.path())
        .args(["claude", "launch", "--auto", "--dry-run", "--json"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Synchronize with the first output byte, then stop draining the pipe.
    let mut first = [0];
    child
        .stdout
        .as_mut()
        .unwrap()
        .read_exact(&mut first)
        .unwrap();
    assert_eq!(first, [b'{']);
    // SAFETY: this PID belongs to our unreaped child.
    assert_eq!(
        unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGTERM) },
        0
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert_eq!(status.signal(), Some(libc::SIGTERM));
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("SIGTERM was deferred during failed preview output");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn special_launch_state_files_fail_without_waiting_for_a_fifo_peer() {
    use std::time::{Duration, Instant};

    for (name, preview) in [
        ("lock", false),
        ("recent.json", false),
        ("recent.json", true),
        ("weights.json", false),
        ("weights.json", true),
    ] {
        let root = support::tempdir().unwrap();
        let state = root.path().join(".jig/auto-launch");
        fs::create_dir_all(&state).unwrap();
        assert!(
            Command::new("mkfifo")
                .arg(state.join(name))
                .status()
                .unwrap()
                .success()
        );
        let mut command = codex_fixture(root.path());
        command.args(["codex", "launch", "--auto"]);
        if preview {
            command.args(["--dry-run", "--json"]);
        }
        let mut child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("automatic selection blocked on {name} (preview={preview})");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let message = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(message.contains(name), "{message}");
    }
}
