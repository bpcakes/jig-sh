use std::fs;

use super::{discover_homes_in, inspect_auto_exclude};

mod auto_selection;

#[test]
fn auto_exclude_marker_marks_homes_and_deduplicates_symlink_aliases() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for name in [".claude", ".claude-reserved", ".claude-worker"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    fs::write(root.join(".claude-reserved/.jig-no-auto"), "").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join(".claude-reserved"), root.join(".claude-a-alias"))
        .unwrap();

    let homes = discover_homes_in(root, root.join(".claude"), true);
    assert!(homes.warnings.is_empty(), "{:?}", homes.warnings);
    let report = homes.report();
    assert_eq!(report["outcome"], "complete");
    let entries = report["homes"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["name"], "claude");
    assert_eq!(entries[0]["auto_excluded"], false);
    let reserved = entries
        .iter()
        .find(|entry| entry["auto_excluded"] == true)
        .expect("reserved home or its symlink alias must be marked auto_excluded");
    assert_eq!(
        fs::canonicalize(reserved["path"].as_str().unwrap()).unwrap(),
        fs::canonicalize(root.join(".claude-reserved")).unwrap()
    );
    let worker = entries
        .iter()
        .find(|entry| entry["name"] == "claude-worker")
        .unwrap();
    assert_eq!(worker["auto_excluded"], false);

    // Dual-mode default home (native + explicit CLAUDE_CONFIG_DIR=~/.claude)
    // shares the same exclusion state without duplicating marker checks.
    fs::write(root.join(".claude/.jig-no-auto"), "").unwrap();
    let dual = discover_homes_in(root, root.join(".claude"), false);
    assert!(dual.warnings.is_empty(), "{:?}", dual.warnings);
    let dual_report = dual.report();
    let dual_defaults = dual_report["homes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["name"] == "claude")
        .collect::<Vec<_>>();
    assert_eq!(dual_defaults.len(), 2);
    assert_eq!(dual_defaults[0]["default_config"], true);
    assert_eq!(dual_defaults[0]["auto_excluded"], true);
    assert_eq!(dual_defaults[1]["default_config"], false);
    assert_eq!(dual_defaults[1]["auto_excluded"], true);
}

#[cfg(unix)]
#[test]
fn non_regular_and_unreadable_auto_exclude_markers_fail_closed_with_warning() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();

    // Native default as a regular file must keep its single existing warning
    // and must not be marked excluded.
    fs::write(root.join(".claude"), "not a directory").unwrap();
    let file_default = discover_homes_in(root, root.join(".claude"), true);
    assert_eq!(file_default.warnings.len(), 1);
    assert_eq!(file_default.report()["homes"][0]["auto_excluded"], false);
    fs::remove_file(root.join(".claude")).unwrap();

    // Directory marker fails closed with a warning.
    let dir_home = root.join(".claude-dir");
    fs::create_dir_all(dir_home.join(".jig-no-auto")).unwrap();
    let (excluded, warning) = inspect_auto_exclude(&dir_home);
    assert!(excluded);
    assert!(warning.unwrap().contains("not a regular file"));

    // Symlink marker fails closed with a warning.
    let link_home = root.join(".claude-link");
    fs::create_dir(&link_home).unwrap();
    symlink(root.join("missing-target"), link_home.join(".jig-no-auto")).unwrap();
    let (excluded, warning) = inspect_auto_exclude(&link_home);
    assert!(excluded);
    assert!(warning.unwrap().contains("not a regular file"));

    // Unreadable home directory fails closed with a warning (when not root).
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } != 0 {
        let locked_home = root.join(".claude-locked");
        fs::create_dir(&locked_home).unwrap();
        fs::set_permissions(&locked_home, fs::Permissions::from_mode(0o000)).unwrap();
        let check = inspect_auto_exclude(&locked_home);
        fs::set_permissions(&locked_home, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(check.0);
        assert!(
            check
                .1
                .unwrap()
                .contains("Failed to check Claude auto-exclusion marker")
        );
    }
}

#[cfg(unix)]
#[test]
fn inaccessible_symlinked_default_home_fails_closed_as_excluded() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let parent = root.join("locked-parent");
    let target = parent.join("target");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join(".jig-no-auto"), "").unwrap();
    symlink(&target, root.join(".claude")).unwrap();
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o000)).unwrap();

    let homes = discover_homes_in(root, root.join(".claude"), true);
    let report = homes.report();
    let (choices, _, _) = super::provider::discover_with_inspection(
        homes,
        crate::agent_provider::InspectionMode::Headless,
    );
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();

    assert_eq!(report["outcome"], "partial");
    assert_eq!(report["homes"][0]["name"], "claude");
    assert_eq!(report["homes"][0]["auto_excluded"], true);
    assert!(choices[0].auto_excluded);
}
