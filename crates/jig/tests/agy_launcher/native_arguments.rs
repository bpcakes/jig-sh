use super::*;

#[test]
fn acp_cannot_override_the_selected_home_in_either_flag_spelling() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".gemini-work")).unwrap();
    stub(root, "#!/bin/sh\ntouch spawned\n");
    for prefix in [
        vec!["acp"],
        vec!["--", "acp"],
        vec!["--model", "example", "acp"],
        vec!["--use_local_chrome", "acp"],
        vec!["--example-flag", "acp"],
        vec!["--example-flag", "--", "acp"],
    ] {
        for flags in [
            vec!["--gemini-dir=/other"],
            vec!["-app-data-dir", "other"],
            vec!["--gemini_dir", "other"],
            vec!["--app_data_dir=other"],
        ] {
            let result = jig(root)
                .args(["launch", "work", "--"])
                .args(&prefix)
                .args(flags)
                .output()
                .unwrap();
            assert!(!result.status.success());
            assert!(
                String::from_utf8_lossy(&result.stderr).contains("select the profile with HOME")
            );
            assert!(!root.join("spawned").exists());
        }
    }
}

#[test]
fn mcp_server_arguments_are_forwarded_verbatim_after_native_options() {
    let temp = support::tempdir().unwrap();
    for native in [
        vec![
            "mcp",
            "add",
            "example",
            "--",
            "example-server",
            "--app_data_dir=/data",
        ],
        vec![
            "--",
            "mcp",
            "add",
            "--env",
            "EXAMPLE=value",
            "example",
            "example-server",
            "--gemini-dir",
            "a b",
        ],
        vec!["acp", "--agent", "--gemini-dir=literal"],
    ] {
        let result = report(
            jig(temp.path())
                .args(["launch", "default", "--dry-run", "--json", "--"])
                .args(&native)
                .output()
                .unwrap(),
        );
        assert_eq!(result["args"], json!(native));
    }
}

#[test]
fn resume_owns_its_selector_and_launch_still_accepts_native_session_options() {
    let temp = support::tempdir().unwrap();
    for native in [
        vec!["--conversation", SESSION],
        vec!["--resume=another"],
        vec!["-r", "another"],
        vec!["--continue"],
        vec!["-c"],
    ] {
        let out = jig(temp.path())
            .args(["resume", SESSION, "--dry-run", "--json", "--"])
            .args(&native)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("conversation selectors conflict"));
        let launch = report(
            jig(temp.path())
                .args(["launch", "default", "--dry-run", "--json", "--"])
                .args(&native)
                .output()
                .unwrap(),
        );
        assert_eq!(launch["args"], json!(native));
    }
    let preview = report(
        jig(temp.path())
            .args([
                "resume",
                SESSION,
                "--home",
                "default",
                "--dry-run",
                "--json",
                "--",
                "-p",
                "--resume=literal",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(
        preview["args"],
        json!(["--conversation", SESSION, "-p", "--resume=literal"])
    );
}

#[test]
fn invalid_launch_flags_fail_before_discovery_or_the_picker() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    stub(root, "#!/bin/sh\ntouch spawned\n");
    for args in [vec!["launch", "--auto", "--dry-run"], vec!["launch"]] {
        let output = jig(root)
            .args(args)
            .args(["--", "--gemini_dir=other"])
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("select the profile with HOME"));
        assert!(!root.join("spawned").exists());
    }
}

#[test]
fn resume_rejects_subcommands_but_accepts_their_names_as_option_values() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    for native in [
        vec!["conversations", "list"],
        vec!["--", "conversations", "clean"],
        vec!["--model", "conversations", "acp"],
        vec!["--remote-control", "usage"],
    ] {
        let output = jig(root)
            .args(["resume", SESSION, "--dry-run", "--json", "--"])
            .args(native)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("Native Antigravity subcommands"));
    }
    let native = [
        "--model",
        "conversations",
        "-p",
        "mcp",
        "--agent=usage",
        "--remote-control-name",
        "usage",
    ];
    let result = report(
        jig(root)
            .args([
                "resume",
                SESSION,
                "--home",
                "default",
                "--dry-run",
                "--json",
                "--",
            ])
            .args(native)
            .output()
            .unwrap(),
    );
    assert_eq!(
        result["args"],
        json!([["--conversation", SESSION].as_slice(), &native].concat())
    );
}

#[test]
fn nonlocal_modes_are_checked_before_local_lookup_and_only_for_resume() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    stub(root, "#!/bin/sh\ntouch spawned\n");
    for args in [
        vec!["--remote-agent"],
        vec!["-remote-agent=T"],
        vec!["--remote-agent=1"],
        vec!["--remote-agent=false", "--remote-agent=True"],
        vec!["--noremote-agent", "--remote-agent"],
        vec!["--hub"],
        vec!["-hub=T"],
        vec!["--nohub", "--hub=1"],
        vec!["--hub", "--remote-agent=false"],
        vec!["--remote-agent", "--nohub"],
    ] {
        let output = jig(root)
            .args(["resume", SESSION, "--"])
            .args(&args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("cannot resume a local conversation")
        );
        let launch = report(
            jig(root)
                .args(["launch", "default", "--dry-run", "--json", "--"])
                .args(&args)
                .output()
                .unwrap(),
        );
        assert_eq!(launch["args"], json!(args));
    }
    for args in [
        vec!["--remote-agent=0"],
        vec!["--remote-agent", "-remote-agent=FALSE"],
        vec!["--remote-agent", "-noremote-agent"],
        vec!["--remote-control", "-p", "--remote-agent"],
        vec!["--hub=false", "--remote-control", "--hub-port", "8080"],
        vec!["--hub", "--nohub", "--hub-port=8080"],
        vec!["--hub", "-hub=FALSE", "-p", "--hub"],
    ] {
        let resume = report(
            jig(root)
                .args([
                    "resume",
                    SESSION,
                    "--home",
                    "default",
                    "--dry-run",
                    "--json",
                    "--",
                ])
                .args(&args)
                .output()
                .unwrap(),
        );
        assert_eq!(
            resume["args"],
            json!([["--conversation", SESSION].as_slice(), &args].concat())
        );
    }
    assert!(!root.join("spawned").exists());
}

#[test]
fn session_flags_after_booleans_keep_native_values_and_reserved_boundaries() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let preview = |args: &[&str]| {
        jig(root)
            .args([
                "resume",
                SESSION,
                "--home",
                "default",
                "--dry-run",
                "--json",
                "--",
            ])
            .args(args)
            .output()
            .unwrap()
    };
    for args in [
        vec!["--use_local_chrome", "-p", "hello"],
        vec!["--nouse_local_chrome", "-p", "hello"],
        vec![
            "--silent_init",
            "--model",
            "conversations",
            "-p",
            "--gemini_dir=literal",
        ],
        vec!["--example-flag", "--sandbox", "-p", "hello"],
        vec!["--example-flag", "--sandbox", "-p", "--gemini_dir=literal"],
    ] {
        assert_eq!(
            report(preview(&args))["args"],
            json!([["--conversation", SESSION].as_slice(), &args].concat())
        );
    }
    for (args, reason) in [
        (
            vec!["--use_local_chrome", "-p", "hello", "--gemini_dir=other"],
            "home-routing",
        ),
        (
            vec!["--use_local_chrome", "-p", "hello", "conversations", "list"],
            "subcommands",
        ),
        (
            vec!["--example-flag", "-p", "--remote-agent"],
            "local conversation",
        ),
        (
            vec!["--example-flag", "-p", "--app_data_dir=other"],
            "home-routing",
        ),
        (
            vec!["--example-flag", "-p", "conversations", "list"],
            "subcommands",
        ),
    ] {
        let output = preview(&args);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains(reason));
    }
}
