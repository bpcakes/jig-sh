use super::*;

#[test]
fn legacy_config_and_retained_work_survive_loop_retirement() {
    let repo = tempdir().unwrap();
    let root = repo.path();
    write_v6_command_test_repo(root, "true");
    let config = root.join(".jig.toml");
    let configured = format!(
        "{}\n[[loop.workflows]]\nid = 'example-task'\nkind = 'codex_task'\nschedule = '0 12 * * *'\nprompt_file = 'example-task.md'\n",
        fs::read_to_string(&config).unwrap()
    );
    fs::write(&config, &configured).unwrap();

    let evidence = root.join(".git/jig/loop/evidence/example.json");
    fs::create_dir_all(evidence.parent().unwrap()).unwrap();
    fs::write(&evidence, b"retained evidence").unwrap();
    let retained = root.join(".agent/runtime/loop/worktrees/tasks/example-task");
    fs::create_dir_all(retained.parent().unwrap()).unwrap();
    let added = Command::new("git")
        .current_dir(root)
        .args(["worktree", "add", "--detach"])
        .arg(&retained)
        .arg("HEAD")
        .output()
        .unwrap();
    assert!(added.status.success(), "{added:?}");
    let unsaved = retained.join("uncommitted.txt");
    fs::write(&unsaved, b"retained work").unwrap();

    for subject in [
        "dispatch",
        "tick",
        "run",
        "status",
        "show",
        "clear-attempt",
        "acknowledge-occurrence",
    ] {
        let retired = jig()
            .current_dir(root)
            .args(["--json", "loop", subject])
            .output()
            .unwrap();
        assert_eq!(retired.status.code(), Some(2), "{retired:?}");
        let error: Value = serde_json::from_slice(&retired.stdout).unwrap();
        assert_eq!(error["error"]["kind"], "usage");
    }

    let check = jig()
        .current_dir(root)
        .args(["check", "api:test", "--json"])
        .output()
        .unwrap();
    assert!(check.status.success(), "{check:?}");
    assert_eq!(fs::read_to_string(config).unwrap(), configured);
    assert_eq!(fs::read(evidence).unwrap(), b"retained evidence");
    assert_eq!(fs::read(unsaved).unwrap(), b"retained work");
    let status = Command::new("git")
        .current_dir(&retained)
        .args(["status", "--porcelain"])
        .output()
        .unwrap();
    assert!(status.status.success(), "{status:?}");
    assert_eq!(status.stdout, b"?? uncommitted.txt\n");
}
