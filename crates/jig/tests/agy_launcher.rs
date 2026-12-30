#![cfg(unix)]

#[path = "agy_launcher/home_resolution.rs"]
mod home_resolution;
#[path = "agy_launcher/inspection.rs"]
mod inspection;
#[path = "agy_launcher/native_arguments.rs"]
mod native_arguments;
#[path = "agy_launcher/profile_routing.rs"]
mod profile_routing;
mod support;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

const SESSION: &str = "2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f";

fn jig(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_jig"));
    cmd.arg("agy")
        .current_dir(root)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env("JIG_AGY_BIN", root.join("example-agy"))
        .stdin(Stdio::null());
    cmd
}

fn report(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn stub(root: &Path, script: &str) {
    let bin = root.join("example-agy");
    fs::write(&bin, script).unwrap();
    fs::set_permissions(bin, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn discovery_and_previews_resolve_real_names_paths_and_native_mode_without_spawning() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let profile = root.join(".config/agy-profiles/work");
    fs::create_dir_all(&profile).unwrap();
    symlink(&profile, root.join(".gemini-alias")).unwrap();
    let homes = report(jig(root).args(["homes", "--json"]).output().unwrap());
    assert_eq!(homes["homes"].as_array().unwrap().len(), 2);
    assert_eq!(homes["homes"][0]["name"], "default");
    assert_eq!(homes["outcome"], "complete");
    for name in [
        "work",
        "alias",
        "~/.config/agy-profiles/work",
        "./.gemini-alias",
    ] {
        let v = report(
            jig(root)
                .args(["launch", name, "--dry-run", "--json", "--", "-p", "a b"])
                .output()
                .unwrap(),
        );
        assert_eq!(
            v["args"],
            json!([
                format!("--gemini_dir={}", profile.canonicalize().unwrap().display()),
                "--app_data_dir=antigravity-cli",
                "-p",
                "a b"
            ])
        );
    }
    let v = report(
        jig(root)
            .args(["launch", "default", "--dry-run", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(v["args"], json!([]));
    assert_eq!(v["default_config"], true);
    assert!(!root.join(".gemini").exists());
    fs::create_dir(root.join(".gemini-work")).unwrap();
    assert!(
        !jig(root)
            .args(["launch", "work", "--dry-run"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn resume_checks_current_and_legacy_filenames_and_requires_unique_coverage() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let conversation = Path::new("antigravity-cli/conversations").join(format!("{SESSION}.db"));
    let file = root.join(".gemini-example").join(&conversation);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file.with_extension("pb"), b"legacy fixture").unwrap();
    let run = || {
        jig(root)
            .args([
                "resume",
                &SESSION.to_uppercase(),
                "--dry-run",
                "--json",
                "--",
                "--model",
                "example",
            ])
            .output()
            .unwrap()
    };
    let v = report(run());
    assert_eq!(v["command"], "agy resume");
    assert_eq!(
        &v["args"].as_array().unwrap()[2..],
        json!(["--conversation", SESSION, "--model", "example"])
            .as_array()
            .unwrap()
    );
    fs::write(&file, b"current fixture").unwrap();
    assert!(
        run().status.success(),
        "two formats in one home are one match"
    );
    symlink(root.join("absent"), root.join(".gemini-absent")).unwrap();
    assert!(run().status.success());
    symlink(root.join(".gemini-loop"), root.join(".gemini-loop")).unwrap();
    assert!(String::from_utf8_lossy(&run().stdout).contains("incomplete"));
    let second = root
        .join(".gemini")
        .join(&conversation)
        .with_extension("pb");
    fs::create_dir_all(second.parent().unwrap()).unwrap();
    fs::write(second, b"copy").unwrap();
    assert!(String::from_utf8_lossy(&run().stdout).contains("multiple homes"));
    let explicit = report(
        jig(root)
            .args([
                "resume",
                SESSION,
                "--home",
                "default",
                "--dry-run",
                "--json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(explicit["args"], json!(["--conversation", SESSION]));
    assert!(
        !jig(root)
            .args(["resume", "../invalid", "--home", "default", "--dry-run"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn automatic_resume_checks_the_owner_after_the_version_probe() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let conversations = Path::new("antigravity-cli/conversations");
    let original = root.join(".gemini-work").join(conversations);
    let destination = root.join(".gemini").join(conversations);
    fs::create_dir_all(&original).unwrap();
    fs::create_dir_all(&destination).unwrap();
    stub(
        root,
        r#"#!/bin/sh
if [ "$1" = --version ]; then
  if [ -n "$EXAMPLE_FILE" ]; then
    mv ".gemini-work/antigravity-cli/conversations/$EXAMPLE_FILE" ".gemini/antigravity-cli/conversations/" || exit 1
  fi
  echo 1.5.26
else
  printf '%s\n' "${AGY_CLI_FORCE_FILE_TOKEN_STORAGE:-native}" "$@" > launched
fi
"#,
    );
    for extension in ["db", "pb"] {
        let file = format!("{SESSION}.{extension}");
        fs::write(original.join(&file), b"example").unwrap();
        let output = jig(root)
            .env("EXAMPLE_FILE", &file)
            .args(["resume", SESSION])
            .output()
            .unwrap();
        assert!(destination.join(&file).is_file());
        assert!(
            !output.status.success(),
            "resume handed off after {file} moved"
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains(SESSION));
        assert!(!root.join("launched").exists());
        // A fresh lookup now selects the native owner.
        assert!(
            jig(root)
                .args(["resume", SESSION])
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(
            fs::read_to_string(root.join("launched")).unwrap(),
            format!("native\n--conversation\n{SESSION}\n")
        );
        fs::remove_file(root.join("launched")).unwrap();
        fs::remove_file(destination.join(file)).unwrap();
    }
    // Moving only the database leaves a legacy copy behind, so the owner is now ambiguous.
    let database = format!("{SESSION}.db");
    fs::write(original.join(&database), b"example").unwrap();
    fs::write(original.join(format!("{SESSION}.pb")), b"example").unwrap();
    let ambiguous = jig(root)
        .args(["resume", SESSION])
        .env("EXAMPLE_FILE", &database)
        .output()
        .unwrap();
    assert!(!ambiguous.status.success());
    assert!(String::from_utf8_lossy(&ambiguous.stderr).contains("--home"));
    assert!(!root.join("launched").exists());
    fs::remove_file(original.join(format!("{SESSION}.pb"))).unwrap();
    fs::remove_file(destination.join(database)).unwrap();
    // Explicit resume delegates to agy even when Jig cannot find the UUID.
    assert!(
        jig(root)
            .args(["resume", SESSION, "--home", "work"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        fs::read_to_string(root.join("launched"))
            .unwrap()
            .starts_with("1\n--gemini_dir=")
    );
}

#[test]
fn auto_inspects_and_executes_with_the_same_profile() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".gemini-work")).unwrap();
    stub(
        root,
        r#"#!/bin/sh
[ -z "${ANTIGRAVITY_GEMINI_DIR+x}${ANTIGRAVITY_APP_DATA_DIR+x}" ] || exit 80
case "$1" in
  --version) echo 1.5.25; exit 0 ;;
  --gemini_dir=*)
    [ "$2" = "--app_data_dir=antigravity-cli" ] && [ "$AGY_CLI_FORCE_FILE_TOKEN_STORAGE" = 1 ] || exit 81
    shift 2
    remaining=1
    ;;
  *) [ -z "$AGY_CLI_FORCE_FILE_TOKEN_STORAGE" ] || exit 82; remaining=0 ;;
esac
if [ "$1" = usage ]; then
  [ "$2" = "--json" ] || exit 83
  [ "$AGY_CLI_DISABLE_AUTO_UPDATE" = true ] || exit 84
  printf '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":1}]},{"name":"Third-party","buckets":[{"id":"3p-5h","window":"5h","remaining_fraction":%s,"reset_time":"%s"}]}]}}}\n' "$remaining" "${EXAMPLE_RESET}"
  exit 0
fi
[ "$AGY_CLI_DISABLE_AUTO_UPDATE" = false ] || exit 85
printf '%s\n' "$AGY_CLI_FORCE_FILE_TOKEN_STORAGE" "$#"
printf '<%s>\n' "$@"
pwd -P
exit 37
"#,
    );
    let command = || {
        let mut cmd = jig(root);
        let reset = chrono::Utc::now() + chrono::Duration::minutes(30);
        cmd.env("EXAMPLE_RESET", reset.to_rfc3339());
        cmd.env("AGY_CLI_DISABLE_AUTO_UPDATE", "false");
        cmd.env("ANTIGRAVITY_GEMINI_DIR", "ambient-root");
        cmd.env("ANTIGRAVITY_APP_DATA_DIR", "ambient-state");
        cmd
    };
    let value = report(
        command()
            .args(["launch", "--auto", "--dry-run", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(value["selection"]["selected_index"], 1);
    assert_eq!(
        value["selection"]["candidates"][1]["assessment"]["weekly"]["remaining_percent"],
        100.0
    );
    assert_eq!(
        value["selection"]["candidates"][0]["assessment"]["reason"],
        "exhausted"
    );
    let output = command()
        .args(["launch", "--auto", "--", "-p", "a b", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(37));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!(
            "1\n3\n<-p>\n<a b>\n<--json>\n{}\n",
            root.canonicalize().unwrap().display()
        )
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("jig agy | launch --auto"), "{stderr}");
    assert!(stderr.contains("preparing launch"), "{stderr}");
}

#[test]
fn automatic_selection_excludes_a_full_window_with_a_fractional_expired_reset() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".gemini-work")).unwrap();
    stub(
        root,
        r#"#!/bin/sh
case "$1" in
  --version) echo 1.5.25; exit 0 ;;
  --gemini_dir=*) balance='"remaining_fraction":0.9,"remaining_amount":42' ;;
  *) balance='"remaining_fraction":1,"reset_time":"1970-01-01T00:00:00.500Z"' ;;
esac
echo '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini","buckets":[{"id":"gemini-5h","window":"5h",'"$balance"'}]}]}}}'
"#,
    );
    let launch = report(
        jig(root)
            .args(["launch", "--auto", "--dry-run", "--json"])
            .output()
            .unwrap(),
    );
    let selection = &launch["selection"];
    assert_eq!(
        selection["candidates"][0]["assessment"]["reason"],
        "stale_usage"
    );
    assert_eq!(
        selection["candidates"][1]["assessment"]["remaining_percent"],
        90.0
    );
    assert_eq!(selection["selected_index"], 1);
}

#[test]
fn quota_displays_both_balances_and_a_count_only_pool_prevents_auto_scoring() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let payload = json!({"status":"SUCCESS","command":{"name":"usage","data":{"groups":[
        {"name":"Gemini","buckets":[
            {"id":"gemini-5h","window":"5h","remaining_fraction":0.25},
            {"id":"gemini-weekly","window":"weekly","remaining_fraction":0.5,"remaining_amount":42}
        ]},
        {"name":"Example pool","buckets":[{"id":"example-weekly","window":"weekly","remaining_amount":0,
            "reset_time":"2030-01-01T00:00:00Z"}]}
    ]}}});
    fs::write(root.join("quota.json"), payload.to_string()).unwrap();
    stub(
        root,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 1.5.25; else cat quota.json; fi\n",
    );
    let listing = report(
        jig(root)
            .args(["homes", "--usage", "--json"])
            .output()
            .unwrap(),
    );
    let home = &listing["homes"][0];
    assert_eq!(listing["outcome"], "complete");
    assert_eq!(home["status"], "authenticated");
    assert_eq!(home["rate_limits"][0]["primary"]["used_percent"], 75.0);
    let weekly = &home["rate_limits"][0]["secondary"];
    assert_eq!(weekly["used_percent"], 50.0);
    assert_eq!(weekly["remaining_amount"], 42);
    let window = &home["rate_limits"][1]["secondary"];
    assert_eq!(window["remaining_amount"], 0);
    assert_eq!(window.get("used_percent"), Some(&Value::Null));
    assert_eq!(window["resets_at"], 1_893_456_000);
    let output = jig(root).args(["homes", "--usage"]).output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("25% left") && text.contains("Example pool: 0 left"));
    assert!(
        text.contains("weekly 50% left · 42 remaining (7d)"),
        "{text}"
    );
    let output = jig(root)
        .args(["launch", "--auto", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let decision: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(decision["error"]["kind"], "no_eligible_home");
    assert_eq!(
        decision["selection"]["candidates"][0]["assessment"]["reason"],
        "usage_unavailable"
    );
}

#[test]
fn unavailable_usage_fails_closed_without_repeating_child_output() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    stub(
        root,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 1.5.25; exit 0; fi\necho 'example-private-diagnostic' >&2\nexit 1\n",
    );
    let output = jig(root)
        .args(["homes", "--usage", "--json"])
        .output()
        .unwrap();
    assert!(output.stderr.is_empty());
    let v = report(output);
    assert_eq!(v["outcome"], "partial");
    assert!(v["homes"][0]["inspection_error"].is_string());
    assert!(!v.to_string().contains("example-private-diagnostic"));
    let output = jig(root)
        .args(["launch", "--auto", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let v: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(v["error"]["kind"], "no_eligible_home");
}

#[test]
fn older_agy_cannot_launch_an_alternate_profile_with_a_shared_login() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".gemini-work")).unwrap();
    stub(
        root,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 1.5.15; else echo launched; fi\n",
    );
    let output = jig(root).args(["launch", "work"]).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("1.5.16"));
    assert!(output.stdout.is_empty());
    assert_eq!(
        jig(root)
            .args(["launch", "default"])
            .output()
            .unwrap()
            .stdout,
        b"launched\n"
    );
}
