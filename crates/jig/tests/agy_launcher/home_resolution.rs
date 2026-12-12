use super::*;

#[test]
fn generated_launcher_uses_the_callers_relative_profile_outside_the_repository() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let repo = root.join("ExampleProject");
    let scripts = repo.join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(repo.join(".jig.toml"), "invalid configuration").unwrap();
    let caller = root.join("caller");
    let profile = caller.join("profile");
    fs::create_dir_all(&profile).unwrap();
    let launcher = scripts.join("jig");
    let installer = scripts.join("install-jig.sh");
    let template =
        include_str!("../../../jig-bootstrap/src/embedded_template_snapshots/scripts/jig.jinja");
    fs::write(
        &launcher,
        template.replace(
            "<<[ _jig.contract_version ]>>",
            &jig_context::CURRENT_CONTRACT_VERSION.to_string(),
        ),
    )
    .unwrap();
    fs::write(&installer, "#!/bin/sh\nprintf '%s\\n' \"$JIG_DEV_BIN\"\n").unwrap();
    for path in [&launcher, &installer] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let preview = report(
        Command::new(launcher)
            .current_dir(&caller)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", root)
            .env("JIG_DEV_BIN", env!("CARGO_BIN_EXE_jig"))
            .args(["--json", "agy", "launch", "./profile", "--dry-run"])
            .output()
            .unwrap(),
    );
    assert_eq!(preview["default_config"], false);
    assert_eq!(
        preview["args"][0],
        format!("--gemini_dir={}", profile.canonicalize().unwrap().display())
    );
}

#[test]
fn only_the_native_directory_route_can_substitute_the_default() {
    let temp = support::tempdir().unwrap();
    let home = temp.path().join("ExampleHome");
    let root = home.as_path();
    let mirror = root.join("mirror");
    let entry = mirror.join(".gemini");
    fs::create_dir_all(entry.join("antigravity-cli")).unwrap();
    fs::create_dir(root.join(".gemini")).unwrap();
    symlink(root, root.join("home-alias")).unwrap();
    symlink(&mirror, root.join("mirror-alias")).unwrap();
    let mut cases = vec![
        ("home-alias/.gemini", true),
        ("mirror/.gemini", false),
        ("mirror-alias/.gemini/antigravity-cli/..", false),
    ];
    if temp.path().join("examplehome").is_dir() {
        cases.push(("../examplehome/.gemini", true));
    }
    for (selector, native) in cases {
        for args in [
            vec!["launch", selector],
            vec!["resume", SESSION, "--home", selector],
        ] {
            let preview = report(
                jig(root)
                    .args(args)
                    .args(["--dry-run", "--json"])
                    .output()
                    .unwrap(),
            );
            assert_eq!(preview["default_config"], native, "{selector}");
            if !native {
                assert_eq!(
                    preview["args"][0],
                    format!("--gemini_dir={}", entry.canonicalize().unwrap().display())
                );
            }
        }
    }
}

#[test]
fn a_profile_that_becomes_available_during_version_check_invalidates_resume() {
    for (name, saved, file_target) in [
        (".gemini", "saved", false),
        (".gemini-mirror", "saved", false),
        (".config/agy-profiles/mirror", "saved", false),
        (".config/agy-profiles", "saved/mirror", false),
        (".config/agy-profiles/mirror", "saved", true),
        (".gemini-mirror", "saved", true),
    ] {
        let temp = support::tempdir().unwrap();
        let root = temp.path();
        let route = root.join(name);
        fs::create_dir_all(route.parent().unwrap()).unwrap();
        symlink(root.join("offline"), &route).unwrap();
        if file_target {
            fs::write(root.join("offline"), b"ordinary file").unwrap();
            let listing = report(jig(root).args(["homes", "--json"]).output().unwrap());
            assert_eq!(listing["outcome"], "complete");
            assert_eq!(listing["warnings"], json!([]));
        }
        for (dir, extension) in [(".gemini-work", "db"), (saved, "pb")] {
            let store = root.join(dir).join("antigravity-cli/conversations");
            fs::create_dir_all(&store).unwrap();
            fs::write(store.join(format!("{SESSION}.{extension}")), b"example").unwrap();
        }
        stub(
            root,
            r#"#!/bin/sh
if [ "$1" = --version ]; then
  if [ -n "$EXAMPLE_RESTORE" ]; then
    if [ -f offline ]; then mv offline prior-file || exit 1; fi
    mv saved offline || exit 1
  fi
  echo 1.5.26
else
  touch launched
fi
"#,
        );
        let run = || {
            let mut command = jig(root);
            command.args(["resume", SESSION]);
            command
        };
        assert!(run().status().unwrap().success());
        fs::remove_file(root.join("launched")).unwrap();
        let output = run().env("EXAMPLE_RESTORE", "yes").output().unwrap();
        assert!(route.is_dir());
        assert!(!output.status.success());
        let diagnostic = String::from_utf8_lossy(&output.stderr);
        assert!(
            diagnostic.contains(name) && diagnostic.contains("--home"),
            "{diagnostic}"
        );
        assert!(!root.join("launched").exists());
        let retry = run().output().unwrap();
        assert!(String::from_utf8_lossy(&retry.stderr).contains("multiple homes"));
        assert!(run().args(["--home", "work"]).status().unwrap().success());
        assert!(root.join("launched").exists());
    }
}

#[test]
fn empty_discovery_keeps_diagnostics_without_starting_quota_inspection() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    symlink("missing-target", root.join(".gemini")).unwrap();
    stub(root, "#!/bin/sh\ntouch spawned\nexit 1\n");
    let listing = report(
        jig(root)
            .args(["homes", "--usage", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(listing["outcome"], "partial");
    assert_eq!(listing["homes"], json!([]));
    assert!(listing["warnings"][0].as_str().unwrap().contains(".gemini"));
    let output = jig(root)
        .args(["launch", "--auto", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let decision: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(decision["error"]["kind"], "no_eligible_home");
    assert_eq!(decision["selection"]["warnings"], listing["warnings"]);
    let output = jig(root).args(["launch", "--auto"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(diagnostic.contains("No Antigravity homes"), "{diagnostic}");
    assert!(
        diagnostic.contains(listing["warnings"][0].as_str().unwrap()),
        "{diagnostic}"
    );
    assert!(!diagnostic.contains("headroom"), "{diagnostic}");
    assert!(!root.join("spawned").exists());
}

#[test]
fn home_report_tracks_path_bytes_lost_in_warnings_even_without_a_row() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    for (name, lossy) in [
        (OsStr::from_bytes(b".gemini-\xff"), true),
        (OsStr::new(".gemini-\u{fffd}"), false),
    ] {
        let temp = support::tempdir().unwrap();
        let root = temp.path();
        match symlink("missing-target", root.join(name)) {
            Ok(()) => {}
            // Some filesystems reject non-UTF-8 names before discovery.
            Err(error) if lossy && error.raw_os_error() == Some(libc::EILSEQ) => continue,
            Err(error) => panic!("creating the dangling link failed: {error}"),
        }
        let listing = report(jig(root).args(["homes", "--json"]).output().unwrap());
        assert_eq!(listing["homes"].as_array().unwrap().len(), 1);
        assert_eq!(listing["outcome"], "partial");
        assert!(
            listing["warnings"][0]
                .as_str()
                .unwrap()
                .contains(".gemini-\u{fffd}")
        );
        assert_eq!(listing["representation_lossy"], lossy);
    }
}

#[test]
fn relative_homes_preserve_native_and_file_logins_through_symlinks() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let account = root.join("account");
    let native = root.join(".gemini");
    let profile = root.join(".config/agy-profiles/work");
    let other = root.join("other");
    fs::create_dir_all(account.join("antigravity-cli")).unwrap();
    fs::create_dir_all(other.join("antigravity-cli")).unwrap();
    fs::create_dir_all(profile.parent().unwrap()).unwrap();
    symlink(&account, &native).unwrap();
    symlink(&account, &profile).unwrap();
    stub(
        root,
        r#"#!/bin/sh
if [ "$1" = --version ]; then echo 1.5.25; exit 0; fi
if [ "$AGY_CLI_FORCE_FILE_TOKEN_STORAGE" = 1 ]; then echo "$1"; else echo native; fi
"#,
    );

    // Both symlinks give the process the same physical working directory.
    let state = native.join("antigravity-cli");
    let physical = state.canonicalize().unwrap();
    let alternate = profile.join("antigravity-cli");
    let unrelated = other.join("antigravity-cli");
    let file_login = |dir: &Path| format!("--gemini_dir={}", dir.canonicalize().unwrap().display());
    for (cwd, pwd, expected) in [
        (&state, Some(&state), "native".to_owned()),
        (&state, None, "native".to_owned()),
        (&state, Some(&physical), "native".to_owned()),
        (&state, Some(&unrelated), "native".to_owned()),
        (&alternate, Some(&alternate), file_login(&account)),
        (&unrelated, Some(&state), file_login(&other)),
    ] {
        for args in [
            vec!["launch", ".."],
            vec!["resume", SESSION, "--home", ".."],
        ] {
            let mut command = jig(root);
            if let Some(pwd) = pwd {
                command.env("PWD", pwd);
            }
            let output = command.current_dir(cwd).args(args).output().unwrap();
            assert!(output.status.success(), "{output:?}");
            assert_eq!(
                String::from_utf8(output.stdout).unwrap().trim(),
                expected,
                "{cwd:?} {pwd:?}"
            );
        }
    }
}

#[test]
fn a_physical_working_directory_can_itself_name_an_alternate_profile() {
    for (name, profiles_target) in [
        (".gemini-work", None),
        (".config/agy-profiles/work", None),
        (".config/agy-profiles/work", Some("storage/agy-profiles")),
        (".config/agy-profiles/work", Some("storage/accounts")),
    ] {
        let temp = support::tempdir().unwrap();
        let root = temp.path();
        if let Some(target) = profiles_target {
            fs::create_dir_all(root.join(target)).unwrap();
            fs::create_dir(root.join(".config")).unwrap();
            symlink(root.join(target), root.join(".config/agy-profiles")).unwrap();
        }
        let profile = root.join(name);
        let state = profile.join("antigravity-cli");
        fs::create_dir_all(&state).unwrap();
        let native = root.join(".gemini");
        symlink(&profile, &native).unwrap();
        let physical = state.canonicalize().unwrap();
        let file_arg = format!("--gemini_dir={}", profile.canonicalize().unwrap().display());
        for (pwd, selector, expected_native) in [
            (Some(native.join("antigravity-cli")), "..", true),
            (Some(state), "..", false),
            (Some(physical.clone()), "..", false),
            (None, "..", false),
            (None, "work", false),
            (None, "default", true),
        ] {
            for args in [
                vec!["launch", selector],
                vec!["resume", SESSION, "--home", selector],
            ] {
                let mut command = jig(root);
                if let Some(pwd) = &pwd {
                    command.env("PWD", pwd);
                }
                let preview = report(
                    command
                        .current_dir(&physical)
                        .args(&args)
                        .args(["--dry-run", "--json"])
                        .output()
                        .unwrap(),
                );
                assert_eq!(
                    preview["default_config"], expected_native,
                    "{name} {profiles_target:?} {pwd:?} {args:?}"
                );
                if !expected_native {
                    assert_eq!(preview["args"][0], file_arg);
                }
            }
        }
    }
}

#[test]
fn parent_directory_routes_preserve_the_selected_login() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let native = root.join(".gemini");
    let state = native.join("antigravity-cli");
    let profiles = root.join(".config/agy-profiles");
    let other = root.join("other");
    fs::create_dir_all(state.join("child")).unwrap();
    fs::create_dir_all(&profiles).unwrap();
    fs::create_dir_all(other.join("child")).unwrap();
    symlink(&native, profiles.join("work")).unwrap();
    symlink(other.join("child"), native.join("link")).unwrap();
    symlink(&state, root.join("state-link")).unwrap();

    for (cwd, selector, target, is_native) in [
        (state.as_path(), "..", &native, true),
        (state.as_path(), "child/../..", &native, true),
        (
            root,
            ".config/agy-profiles/work/antigravity-cli/..",
            &native,
            false,
        ),
        (root, ".gemini/link/..", &other, false),
        (root, "state-link/..", &native, true),
        (
            root,
            ".config/agy-profiles/work/../state-link/..",
            &native,
            true,
        ),
    ] {
        for args in [
            vec!["launch", selector],
            vec!["resume", SESSION, "--home", selector],
        ] {
            let preview = report(
                jig(root)
                    .current_dir(cwd)
                    .args(args)
                    .args(["--dry-run", "--json"])
                    .output()
                    .unwrap(),
            );
            assert_eq!(preview["default_config"], is_native, "{selector}");
            if is_native {
                assert_eq!(Path::new(preview["home"].as_str().unwrap()), native);
            } else {
                assert_eq!(
                    preview["args"][0],
                    format!("--gemini_dir={}", target.canonicalize().unwrap().display())
                );
            }
        }
    }
}

#[test]
fn prefixed_names_check_the_suffix_full_name_and_config_profile() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let suffix = root.join(".gemini-gemini-work");
    let full_name = root.join(".gemini-work");
    let config = root.join(".config/agy-profiles/gemini-work");
    fs::create_dir(&suffix).unwrap();
    fs::create_dir_all(config.parent().unwrap()).unwrap();

    let launch = |name: &str| {
        jig(root)
            .args(["launch", name, "--dry-run", "--json"])
            .output()
            .unwrap()
    };
    let assert_target = |name, path: &Path| {
        assert_eq!(
            report(launch(name))["args"][0],
            format!("--gemini_dir={}", path.canonicalize().unwrap().display())
        );
    };
    let assert_ambiguous = || {
        let output = launch("gemini-work");
        assert!(!output.status.success());
        let error = String::from_utf8_lossy(&output.stdout);
        assert!(
            error.contains("Ambiguous") && error.contains("explicit path"),
            "{error}"
        );
    };
    assert_target("gemini-work", &suffix);
    symlink(&suffix, &full_name).unwrap();
    symlink(&suffix, &config).unwrap();
    assert_target("gemini-work", &suffix);

    fs::remove_file(&config).unwrap();
    fs::create_dir(&config).unwrap();
    assert_ambiguous();
    fs::remove_dir(&config).unwrap();
    fs::remove_file(&full_name).unwrap();
    fs::create_dir(&full_name).unwrap();
    assert_ambiguous();
    assert_target("gemini-gemini-work", &suffix);
    assert_target(full_name.to_str().unwrap(), &full_name);
}
