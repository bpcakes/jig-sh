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
