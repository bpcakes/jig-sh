use super::*;

fn quota_stub(root: &Path, buckets: Value) {
    let response = json!({"status":"SUCCESS","command":{"name":"usage","data":{
        "groups":[{"name":"Gemini","buckets":buckets}]
    }}});
    fs::write(root.join("quota.json"), response.to_string()).unwrap();
    stub(
        root,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 1.5.28; else cat quota.json; fi\n",
    );
}

#[test]
fn incomplete_quota_preserves_balances_without_improving_auto_scores() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    for weekly in [
        json!({"id":"gemini-weekly","window":"weekly"}),
        json!({"id":"gemini-weekly","window":"weekly","remaining_fraction":0.5,
            "reset_time":"example-invalid-reset"}),
    ] {
        quota_stub(
            root,
            json!([
                {"id":"gemini-5h","window":"5h","remaining_fraction":0.9,"remaining_amount":42},
                weekly
            ]),
        );
        let run = |args: &[&str]| jig(root).args(args).output().unwrap();
        let listing = report(run(&["homes", "--usage", "--json"]));
        let home = &listing["homes"][0];
        assert_eq!(listing["outcome"], "partial");
        assert_eq!(home["status"], "authenticated");
        assert!(home["inspection_error"].is_null());
        let limits = &home["rate_limits"][0];
        assert_eq!(limits["primary"]["remaining_amount"], 42);
        assert_eq!(limits["primary"]["used_percent"], 10.0);
        assert_eq!(limits["secondary"]["invalid"], true);
        assert!(!listing.to_string().contains("example-invalid-reset"));
        let output = run(&["homes", "--usage"]);
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("90% left · 42 remaining"), "{text}");
        let weekly_balance = if weekly["remaining_fraction"].is_null() {
            "remaining unavailable"
        } else {
            "50% left"
        };
        assert!(
            text.contains(&format!("weekly {weekly_balance} (7d, partial data)")),
            "{text}"
        );
        let output = run(&["launch", "--auto", "--dry-run", "--json"]);
        assert!(!output.status.success());
        let decision: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(decision["error"]["kind"], "no_eligible_home");
        assert_eq!(decision["selection"]["partial"], true);
        assert_eq!(
            decision["selection"]["candidates"][0]["assessment"]["reason"],
            "invalid_usage"
        );
    }
}

#[test]
fn exhausted_quota_reports_a_headroom_failure_for_a_discovered_home() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    quota_stub(
        root,
        json!([
            {"id":"gemini-5h","window":"5h","remaining_fraction":0}
        ]),
    );
    let output = jig(root).args(["launch", "--auto"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(diagnostic.contains("headroom"), "{diagnostic}");
    assert!(!diagnostic.contains("No Antigravity homes"), "{diagnostic}");
}

#[test]
fn only_the_native_unstarted_marker_gets_a_start_label() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    quota_stub(
        root,
        json!([
            {"id":"gemini-5h","window":"5h","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"},
            {"id":"gemini-weekly","window":"weekly","remaining_fraction":1}
        ]),
    );
    let output = jig(root).args(["homes", "--usage"]).output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains("100% left (5h, not started), weekly 100% left (7d)"),
        "{text}"
    );
}

#[test]
fn owned_bash_probes_ignore_startup_output_but_launch_inherits_it() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".gemini-work")).unwrap();
    let startup = root.join("startup.sh");
    fs::write(&startup, "echo 'example banner'\n").unwrap();
    stub(
        root,
        r#"#!/bin/bash
if [ "$1" = --version ]; then echo 1.5.22; exit 0; fi
if [[ "$1" = --gemini_dir=* ]]; then
  [ "$AGY_CLI_FORCE_FILE_TOKEN_STORAGE" = 1 ] || exit 80
  shift 2
fi
if [ "$1" = usage ]; then
  echo '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini","buckets":[{"id":"gemini-5h","window":"5h","remaining_fraction":0.5}]}]}}}'
else
  echo "launch $AGY_CLI_FORCE_FILE_TOKEN_STORAGE"
fi
"#,
    );
    let run = |args: &[&str]| {
        jig(root)
            .env("BASH_ENV", &startup)
            .args(args)
            .output()
            .unwrap()
    };
    let homes = report(run(&["homes", "--usage", "--json"]));
    assert_eq!(homes["outcome"], "complete", "{homes}");
    for row in homes["homes"].as_array().unwrap() {
        assert_eq!(row["rate_limits"][0]["primary"]["used_percent"], 50.0);
    }
    let launch = run(&["launch", "work"]);
    assert!(launch.status.success(), "{launch:?}");
    assert_eq!(launch.stdout, b"example banner\nlaunch 1\n");
}

#[test]
fn file_login_and_quota_have_independent_inclusive_version_gates() {
    for (version, file_login, usage) in [
        ("1.5.15", false, false),
        ("1.5.16", true, false),
        ("1.5.21", true, false),
        ("1.5.22", true, true),
    ] {
        let temp = support::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir(root.join(".gemini-work")).unwrap();
        stub(
            root,
            r#"#!/bin/sh
if [ "$1" = --version ]; then echo "$EXAMPLE_VERSION"; exit 0; fi
case "$1" in --gemini_dir=*) shift 2;; esac
if [ "$1" = usage ]; then
  touch inspected
  echo '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.5}]}]}}}'
else
  touch launched
fi
"#,
        );
        let run = |args: &[&str]| {
            jig(root)
                .env("EXAMPLE_VERSION", version)
                .args(args)
                .output()
                .unwrap()
        };
        let launch = run(&["launch", "work"]);
        assert_eq!(launch.status.success(), file_login, "{version}: {launch:?}");
        assert_eq!(root.join("launched").exists(), file_login);
        let report = report(run(&["homes", "--usage", "--json"]));
        assert_eq!(root.join("inspected").exists(), usage, "{version}");
        assert_eq!(
            report["outcome"],
            if usage { "complete" } else { "partial" }
        );
        for home in report["homes"].as_array().unwrap() {
            if usage {
                assert_eq!(home["rate_limits"][0]["secondary"]["used_percent"], 50.0);
            } else {
                assert!(
                    home["inspection_error"]
                        .as_str()
                        .unwrap()
                        .contains("1.5.22")
                );
            }
        }
    }
}

#[test]
fn auto_burst_preserves_reservations_when_pool_order_changes() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".gemini-work")).unwrap();
    stub(
        root,
        r#"#!/bin/sh
home=default
case "$1" in
  --version) echo 1.5.25; exit 0 ;;
  --gemini_dir=*) home=work; shift 2 ;;
esac
if [ "$1" = usage ]; then
  a='{"name":"Gemini","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.8}]}'
  b='{"name":"Other","buckets":[{"id":"other-5h","window":"5h","remaining_fraction":0.4}]}'
  if [ "$ORDER" = reverse ]; then groups="$b,$a"; else groups="$a,$b"; fi
  printf '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[%s]}}}\n' "$groups"
else
  echo "$home"
fi
"#,
    );
    let children: Vec<_> = (0..6)
        .map(|i| {
            jig(root)
                .env("ORDER", if i % 2 == 0 { "reverse" } else { "forward" })
                .args(["launch", "--auto"])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let mut work = 0;
    for child in children {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        work += usize::from(output.stdout == b"work\n");
    }
    assert_eq!(work, 3);
    let preview = report(
        jig(root)
            .args(["launch", "--auto", "--dry-run", "--json"])
            .output()
            .unwrap(),
    );
    for candidate in preview["selection"]["candidates"].as_array().unwrap() {
        assert_eq!(candidate["recent_launches"], 3);
    }
}

fn failing_launch_fixture(root: &Path) {
    fs::create_dir(root.join(".gemini-example")).unwrap();
    stub(
        root,
        r#"#!/bin/sh
case "$1" in
  --version)
    if [ -f "$HOME/.jig/auto-launch/recent.json" ]; then
      case "$EXAMPLE_FAILURE" in
        check) echo 1.5.15; exit 0 ;;
        handoff) chmod -x "$0" ;;
        contention)
          touch "$HOME/checking"
          while [ ! -f "$HOME/locked" ]; do sleep 0.01; done
          echo 1.5.15; exit 0 ;;
        signal) kill -TERM "$PPID"; sleep 1 ;;
      esac
    fi
    echo 1.5.25
    exit 0 ;;
  --gemini_dir=*) shift 2; remaining=1 ;;
  *) remaining=0 ;;
esac
if [ "$1" = usage ]; then
  printf '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":%s}]}]}}}\n' "$remaining"
else
  touch "$HOME/launched"
fi
"#,
    );
}

#[test]
fn failed_launch_checks_and_exec_release_the_reservation() {
    for (failure, message) in [
        ("check", "need agy 1.5.16"),
        ("handoff", "Failed to launch Antigravity"),
    ] {
        let temp = support::tempdir().unwrap();
        let root = temp.path();
        failing_launch_fixture(root);
        let output = jig(root)
            .env("EXAMPLE_FAILURE", failure)
            .args(["launch", "--auto"])
            .output()
            .unwrap();
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(message), "{stderr}");
        assert!(!stderr.contains("Could not roll back"), "{stderr}");
        let entries: Value =
            serde_json::from_slice(&fs::read(root.join(".jig/auto-launch/recent.json")).unwrap())
                .unwrap();
        assert_eq!(entries, json!([]));
        assert!(!root.join("launched").exists());
    }
}

#[test]
fn failed_launch_reports_both_the_check_and_rollback_errors() {
    use std::time::{Duration, Instant};

    let temp = support::tempdir().unwrap();
    let root = temp.path();
    failing_launch_fixture(root);
    let mut child = jig(root)
        .env("EXAMPLE_FAILURE", "contention")
        .args(["launch", "--auto"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !root.join("checking").exists() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            panic!(
                "executable check did not start: {:?}",
                child.wait_with_output().unwrap()
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let lock = fs::File::open(root.join(".jig/auto-launch/lock")).unwrap();
    lock.try_lock().unwrap();
    fs::write(root.join("locked"), "").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    for expected in [
        "need agy 1.5.16",
        "Could not roll back",
        "Could not acquire the automatic launch lock",
        "five minutes",
    ] {
        assert!(stderr.contains(expected), "{stderr}");
    }
    assert!(!root.join("launched").exists());
}

#[test]
fn auto_cancellation_during_launch_check_releases_reservation_before_redelivery() {
    use std::os::unix::process::ExitStatusExt;

    let temp = support::tempdir().unwrap();
    let root = temp.path();
    failing_launch_fixture(root);
    let output = jig(root)
        .env("EXAMPLE_FAILURE", "signal")
        .args(["launch", "--auto"])
        .output()
        .unwrap();
    assert_eq!(output.status.signal(), Some(libc::SIGTERM), "{output:?}");
    assert!(!root.join("launched").exists());
    let entries: Value =
        serde_json::from_slice(&fs::read(root.join(".jig/auto-launch/recent.json")).unwrap())
            .unwrap();
    assert_eq!(entries, json!([]));
}
