use super::*;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

#[test]
fn conventional_profile_discovery_agrees_with_bare_name_resolution_on_this_filesystem() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let mixed = root.join(".GEMINI-Work");
    let other = root.join(".gemini-other");
    for profile in [&mixed, &other] {
        let conversations = profile.join("antigravity-cli/conversations");
        fs::create_dir_all(&conversations).unwrap();
        fs::write(conversations.join(format!("{SESSION}.db")), b"fixture").unwrap();
    }

    let bare = jig(root)
        .args(["launch", "Work", "--dry-run", "--json"])
        .output()
        .unwrap();
    let aliases_conventional = root.join(".gemini-Work").is_dir();
    assert_eq!(bare.status.success(), aliases_conventional);
    let listing = report(jig(root).args(["homes", "--json"]).output().unwrap());
    assert_eq!(listing["outcome"], "complete");
    let rows = listing["homes"].as_array().unwrap();
    let row = rows
        .iter()
        .find(|row| row["path"].as_str() == mixed.to_str());
    assert_eq!(row.is_some(), aliases_conventional);
    if let Some(row) = row {
        let listed = report(
            jig(root)
                .args([
                    "launch",
                    row["name"].as_str().unwrap(),
                    "--dry-run",
                    "--json",
                ])
                .output()
                .unwrap(),
        );
        assert_eq!(listed["args"], report(bare)["args"]);
    }

    let resume = jig(root)
        .args(["resume", SESSION, "--dry-run"])
        .output()
        .unwrap();
    if aliases_conventional {
        assert!(!resume.status.success());
        assert!(String::from_utf8_lossy(&resume.stderr).contains("multiple homes"));
    } else {
        assert!(resume.status.success());
    }
}

#[test]
fn backslashes_are_checked_on_the_path_that_agy_receives() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let profiles = root.join(".config/agy-profiles");
    let bad = profiles.join(r"team\west");
    let safe = root.join("team/west");
    fs::create_dir_all(&bad).unwrap();
    fs::create_dir_all(&safe).unwrap();
    symlink(&bad, profiles.join("alias")).unwrap();
    symlink(&safe, profiles.join(r"safe\alias")).unwrap();
    symlink(&bad, root.join(".gemini")).unwrap();
    stub(
        root,
        r#"#!/bin/sh
case "$1" in
  --version) echo 1.5.25 ;;
  *) echo "$1" >> probes; echo 'Please sign in' >&2; exit 1 ;;
esac
"#,
    );
    for selector in [r"team\west", "alias"] {
        for args in [
            vec!["launch", selector],
            vec!["resume", SESSION, "--home", selector],
        ] {
            let output = jig(root)
                .args(args)
                .args(["--dry-run", "--json"])
                .output()
                .unwrap();
            assert!(!output.status.success());
            assert!(String::from_utf8_lossy(&output.stdout).contains("backslashes"));
        }
    }
    assert!(!root.join("probes").exists());
    let listing = report(
        jig(root)
            .args(["homes", "--usage", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(listing["outcome"], "partial");
    assert_eq!(listing["warnings"].as_array().unwrap().len(), 2);
    assert_eq!(listing["homes"].as_array().unwrap().len(), 2);
    let probes = fs::read_to_string(root.join("probes")).unwrap();
    assert_eq!(probes.lines().count(), 2);
    assert!(probes.lines().any(|arg| arg == "usage"));
    let safe_arg = format!("--gemini_dir={}", safe.canonicalize().unwrap().display());
    assert!(probes.lines().any(|arg| arg == safe_arg));

    let native_root = root.join(r"native\home");
    fs::create_dir(&native_root).unwrap();
    let output = jig(&native_root)
        .args(["launch", "default", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("backslashes"));
}

#[test]
fn ambient_authentication_requires_an_explicit_profile_for_launch() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".gemini-work")).unwrap();
    stub(root, "#!/bin/sh\ntouch spawned\n");
    for (key, value) in [
        ("AGY_ADC_AUTH", "true"),
        ("GEMINI_API_KEY", "example"),
        ("AGY_LLM_GATEWAY_URL", "https://gateway.example.invalid"),
    ] {
        let output = jig(root)
            .env(key, value)
            .args(["launch", "--auto", "--dry-run", "--json"])
            .output()
            .unwrap();
        assert!(!output.status.success());
        let diagnostic = String::from_utf8(output.stdout).unwrap();
        assert!(diagnostic.contains(key) && diagnostic.contains("pass HOME explicitly"));
        let listing = report(
            jig(root)
                .env(key, value)
                .args(["homes", "--usage", "--json"])
                .output()
                .unwrap(),
        );
        assert_eq!(listing["outcome"], "partial");
        let homes = listing["homes"].as_array().unwrap();
        assert_eq!(homes.len(), 2);
        for home in homes {
            assert!(home["inspection_error"].as_str().unwrap().contains(key));
            assert_eq!(home["status"], "unknown");
            assert!(home["account"].is_null());
            assert_eq!(home["rate_limits"], json!([]));
        }
        assert!(!root.join("spawned").exists());
        let explicit = jig(root)
            .env(key, value)
            .args(["launch", "default", "--dry-run", "--json"])
            .output()
            .unwrap();
        assert_eq!(report(explicit)["default_config"], true);
    }
    stub(root, "#!/bin/sh\ntest \"$AGY_ADC_AUTH\" = true\n");
    assert!(
        jig(root)
            .env("AGY_ADC_AUTH", "true")
            .args(["launch", "default"])
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn native_and_file_login_keep_separate_identities_at_the_same_directory() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let work = root.join(".config/agy-profiles/work");
    fs::create_dir_all(&work).unwrap();
    symlink(&work, root.join(".gemini")).unwrap();
    symlink(&work, root.join(".gemini-another-name")).unwrap();
    let homes = report(jig(root).args(["homes", "--json"]).output().unwrap());
    let rows = homes["homes"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["default_config"], true);
    assert_eq!(rows[1]["default_config"], false);
    for (name, native) in [
        ("default", true),
        ("~/.gemini", true),
        ("work", false),
        ("~/.config/agy-profiles/work", false),
        ("another-name", false),
    ] {
        let launch = report(
            jig(root)
                .args(["launch", name, "--dry-run", "--json"])
                .output()
                .unwrap(),
        );
        assert_eq!(launch["default_config"], native);
        assert_eq!(launch["args"].as_array().unwrap().is_empty(), native);
    }
    let conversations = work.join("antigravity-cli/conversations");
    fs::create_dir_all(&conversations).unwrap();
    fs::write(conversations.join(format!("{SESSION}.db")), b"fixture").unwrap();
    let lookup = jig(root)
        .args(["resume", SESSION, "--dry-run"])
        .output()
        .unwrap();
    assert!(!lookup.status.success());
    assert!(String::from_utf8_lossy(&lookup.stderr).contains("multiple homes"));
    // The alternate must still run the forced-file-login version check.
    stub(
        root,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 1.5.15; else echo native; fi\n",
    );
    let output = jig(root).args(["launch", "work"]).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("1.5.16"));
    assert_eq!(
        jig(root)
            .args(["launch", "default"])
            .output()
            .unwrap()
            .stdout,
        b"native\n"
    );
}

#[test]
fn each_listed_path_selects_its_login_even_with_a_symlink_and_an_ambiguous_name() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let default = root.join(".gemini");
    let work = root.join(".config/agy-profiles/work");
    fs::create_dir(&default).unwrap();
    fs::create_dir(root.join(".gemini-work")).unwrap();
    fs::create_dir_all(work.parent().unwrap()).unwrap();
    symlink(&default, &work).unwrap();

    let homes = report(jig(root).args(["homes", "--json"]).output().unwrap());
    let rows = homes["homes"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    let listed = rows.iter().find(|r| r["name"] == "work").unwrap();
    assert_eq!(Path::new(listed["path"].as_str().unwrap()), work);
    for row in rows {
        let path = row["path"].as_str().unwrap();
        for args in [
            vec!["launch", path],
            vec!["resume", SESSION, "--home", path],
        ] {
            let launch = report(
                jig(root)
                    .args(args)
                    .args(["--dry-run", "--json"])
                    .output()
                    .unwrap(),
            );
            assert_eq!(launch["home"], path);
            assert_eq!(launch["default_config"], row["default_config"]);
            if row["name"] == "work" {
                assert_eq!(
                    launch["args"][0],
                    format!("--gemini_dir={}", default.canonicalize().unwrap().display())
                );
            }
        }
    }
}

#[test]
fn listed_paths_keep_their_login_when_the_profiles_directory_points_to_home() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    let native = root.join(".gemini");
    let profiles = root.join(".config/agy-profiles");
    fs::create_dir(&native).unwrap();
    fs::create_dir(profiles.parent().unwrap()).unwrap();
    symlink(root, &profiles).unwrap();
    stub(
        root,
        r#"#!/bin/sh
if [ "$1" = --version ]; then echo 1.5.26; exit 0; fi
printf '%s\n' "${AGY_CLI_FORCE_FILE_TOKEN_STORAGE:-native}" "$@"
"#,
    );
    let listing = report(jig(root).args(["homes", "--json"]).output().unwrap());
    let rows = listing["homes"].as_array().unwrap();
    for (path, is_native) in [(&native, true), (&profiles.join(".gemini"), false)] {
        let row = rows
            .iter()
            .find(|row| row["path"].as_str() == path.to_str())
            .unwrap();
        assert_eq!(row["default_config"], is_native);
        let listed = row["path"].as_str().unwrap();
        for args in [
            vec!["launch", listed],
            vec!["resume", SESSION, "--home", listed],
        ] {
            let output = jig(root).args(args).output().unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8(output.stdout).unwrap();
            let mut lines = stdout.lines();
            assert_eq!(
                lines.next(),
                Some(if is_native { "native" } else { "1" }),
                "{listed}"
            );
            if !is_native {
                assert_eq!(
                    lines.next().unwrap(),
                    format!("--gemini_dir={}", native.canonicalize().unwrap().display())
                );
            }
        }
    }
    symlink(root, profiles.with_file_name("home-alias")).unwrap();
    fs::create_dir(root.join("child")).unwrap();
    // Alternate spellings on a case-insensitive volume select the same entry.
    // A separate symlink that also points to HOME keeps native login.
    for (alias, login) in [
        (".config/AGY-PROFILES/.gemini", "1"),
        (".CONFIG/AGY-PROFILES/.gemini", "1"),
        (".config/agy-profiles/child/../.gemini", "1"),
        (".config/home-alias/.gemini", "native"),
        (".GEMINI", "native"),
    ] {
        let path = root.join(alias);
        if path.is_dir() {
            let output = jig(root).arg("launch").arg(path).output().unwrap();
            assert!(output.status.success());
            assert_eq!(
                String::from_utf8_lossy(&output.stdout).lines().next(),
                Some(login),
                "{alias}"
            );
        }
    }
}

#[test]
fn names_with_special_meanings_round_trip_through_listing_launch_and_resume() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    for alias in ["agy", "default", "~", "--auto", "-h"] {
        fs::create_dir_all(root.join(".config/agy-profiles").join(alias)).unwrap();
    }
    let homes = report(jig(root).args(["homes", "--json"]).output().unwrap());
    let rows = homes["homes"].as_array().unwrap();
    assert_eq!(rows.len(), 6);
    for row in rows {
        let name = row["name"].as_str().unwrap();
        for args in [
            vec!["launch", name],
            vec!["resume", SESSION, "--home", name],
        ] {
            let launch = report(
                jig(root)
                    .args(args)
                    .args(["--dry-run", "--json"])
                    .output()
                    .unwrap(),
            );
            assert_eq!(launch["default_config"], row["default_config"]);
            assert_eq!(launch["home"], row["path"]);
        }
    }
    for alias in ["agy", "default"] {
        let launch = report(
            jig(root)
                .args(["launch", alias, "--dry-run", "--json"])
                .output()
                .unwrap(),
        );
        assert_eq!(launch["default_config"], true);
    }
}

#[test]
fn routing_flags_are_reserved_and_literal_option_values_are_preserved() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".gemini-work")).unwrap();
    stub(root, "#!/bin/sh\ntouch spawned\n");
    for args in [
        vec!["launch", "default"],
        vec!["launch", "work"],
        vec!["resume", SESSION, "--home", "work"],
    ] {
        for forwarded in [
            vec!["--gemini_dir=example"],
            vec!["-gemini_dir", "example"],
            vec!["--app_data_dir", "example"],
            vec!["-app_data_dir=example"],
            vec!["-p", "--", "--gemini_dir=example"],
        ] {
            let output = jig(root)
                .args(&args)
                .arg("--")
                .args(forwarded)
                .output()
                .unwrap();
            assert!(!output.status.success());
            assert!(
                String::from_utf8_lossy(&output.stderr).contains("select the profile with HOME")
            );
            assert!(!root.join("spawned").exists());
        }
    }
    let output = jig(root)
        .args(["launch", "default", "--dry-run", "--json", "--"])
        .arg(OsString::from_vec(b"--gemini_dir=\xff".to_vec()))
        .output()
        .unwrap();
    assert!(!output.status.success());
    let literal = [
        "-p",
        "--gemini_dir=example",
        "--model",
        "example",
        "--",
        "--app_data_dir=example",
    ];
    let parsed = report(
        jig(root)
            .args(["launch", "default", "--dry-run", "--json", "--"])
            .args(literal)
            .output()
            .unwrap(),
    );
    assert_eq!(parsed["args"], json!(literal));
}

#[test]
fn broken_native_symlink_is_reported_and_excluded_from_quota_inspection() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    symlink("missing-target", root.join(".gemini")).unwrap();
    fs::create_dir(root.join(".gemini-work")).unwrap();
    stub(
        root,
        r#"#!/bin/sh
case "$1" in
  --version) echo 1.5.25 ;;
  --gemini_dir=*) echo 'Please sign in' >&2; exit 1 ;;
  *) touch native-spawned; exit 1 ;;
esac
"#,
    );
    for args in [vec!["homes", "--json"], vec!["homes", "--usage", "--json"]] {
        let listing = report(jig(root).args(args).output().unwrap());
        assert_eq!(listing["outcome"], "partial");
        assert!(listing["warnings"][0].as_str().unwrap().contains(".gemini"));
        assert_eq!(listing["homes"].as_array().unwrap().len(), 1);
        assert_eq!(listing["homes"][0]["default_config"], false);
        assert!(!root.join("native-spawned").exists());
    }
    assert!(
        !jig(root)
            .args(["launch", "default", "--dry-run"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn replacing_a_profile_during_the_version_check_prevents_exec() {
    let temp = support::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".gemini-work")).unwrap();
    stub(
        root,
        r#"#!/bin/sh
if [ "$1" = --version ]; then
  mv .gemini-work original && mkdir .gemini-work && echo 1.5.25
else
  touch launched
fi
"#,
    );
    let output = jig(root).args(["launch", "work"]).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("changed since selection"));
    assert!(!root.join("launched").exists());
}
