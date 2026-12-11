use super::*;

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
