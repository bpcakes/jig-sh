use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use tempfile::tempdir;

use super::{
    RepositoryFileLeaf, ensure_atomic_noreplace_publication_supported,
    ensure_atomic_noreplace_publication_supported_with, repository_file_commits_match,
    repository_file_fingerprint_at, resolve_init_destination,
    validate_no_reserved_git_metadata_components, validate_portable_planned_file_collisions,
    validate_repository_relative_ancestors, validate_repository_relative_file_leaf,
};
#[cfg(unix)]
use super::{
    repository_directory_commit_at, repository_directory_commit_matches_path,
    repository_file_identity, repository_path_identity, repository_symlink_commit_at,
};

#[test]
fn init_destination_normalizes_current_components_and_rejects_parent_components() {
    let base = tempdir().unwrap();
    let base = fs::canonicalize(base.path()).unwrap();

    assert_eq!(
        resolve_init_destination(Path::new("."), &base).unwrap(),
        base
    );
    assert_eq!(
        resolve_init_destination(Path::new("./nested//./repo"), &base).unwrap(),
        base.join("nested/repo")
    );

    for path in ["..", "missing/../repo", "./nested/../../repo"] {
        let error = resolve_init_destination(Path::new(path), &base)
            .unwrap_err()
            .to_string();
        assert!(error.contains("must not contain '..'"), "{path}: {error}");
        assert!(!base.join("missing").exists());
        assert!(!base.join("nested").exists());
    }
}

#[cfg(unix)]
#[test]
fn init_destination_canonicalizes_only_existing_ancestors_of_missing_tails() {
    use std::os::unix::fs::symlink;

    let temp = tempdir().unwrap();
    let base = fs::canonicalize(temp.path()).unwrap();
    let first = base.join("first");
    let second = base.join("second");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    let link = base.join("link");
    symlink(&first, &link).unwrap();

    assert_eq!(
        resolve_init_destination(&link, &base).unwrap(),
        link,
        "an existing final symlink must remain visible to destination validation"
    );
    let resolved = resolve_init_destination(&link.join("nested/repo"), &base).unwrap();
    assert_eq!(resolved, first.join("nested/repo"));

    fs::remove_file(&link).unwrap();
    symlink(&second, &link).unwrap();
    assert_eq!(
        resolved,
        first.join("nested/repo"),
        "retargeting the spelling after resolution must not redirect init"
    );
}

#[test]
fn portable_planned_files_reject_component_prefix_and_ascii_case_collisions() {
    for paths in [
        [
            Path::new("package.json"),
            Path::new("package.json/app.json"),
        ],
        [Path::new("Web/app.json"), Path::new("web/app.json")],
    ] {
        let error = validate_portable_planned_file_collisions(paths)
            .unwrap_err()
            .to_string();
        assert!(error.contains("Portable planned repository file collision"));
        for path in paths {
            assert!(error.contains(&path.display().to_string()), "{error}");
        }
    }
}

#[test]
fn portable_collision_validation_scales_to_large_plans() {
    let mut paths = (0..50_000)
        .map(|index| PathBuf::from(format!("generated/{index:05}.txt")))
        .collect::<Vec<_>>();
    validate_portable_planned_file_collisions(&paths).unwrap();
    paths.push(PathBuf::from("GENERATED/49999.TXT"));
    let error = validate_portable_planned_file_collisions(&paths)
        .unwrap_err()
        .to_string();
    assert!(error.contains("generated/49999.txt"), "{error}");
    assert!(error.contains("GENERATED/49999.TXT"), "{error}");
}

#[test]
fn file_fingerprints_reject_same_inode_in_place_mutation() {
    let root = tempdir().unwrap();
    let path = root.path().join("state");
    fs::write(&path, b"before-state").unwrap();
    let before = repository_file_fingerprint_at(&path).unwrap();
    fs::write(&path, b"after--state").unwrap();
    let after = repository_file_fingerprint_at(&path).unwrap();
    assert_eq!(before.identity, after.identity);
    assert!(!repository_file_commits_match(&before, &after));
}

#[cfg(unix)]
#[test]
fn retained_directory_and_symlink_handles_reject_recreated_paths() {
    use std::os::unix::fs::symlink;

    let root = tempdir().unwrap();
    let directory = root.path().join("directory");
    let retained_directory = root.path().join("retained-directory");
    fs::create_dir(&directory).unwrap();
    let directory_commit = repository_directory_commit_at(&directory).unwrap();
    fs::rename(&directory, &retained_directory).unwrap();
    fs::create_dir(&directory).unwrap();
    assert!(!repository_directory_commit_matches_path(&directory_commit, &directory).unwrap());

    let link = root.path().join("link");
    let retained_link = root.path().join("retained-link");
    symlink("first", &link).unwrap();
    let link_commit = repository_symlink_commit_at(&link).unwrap();
    fs::rename(&link, &retained_link).unwrap();
    symlink("first", &link).unwrap();
    assert_ne!(
        repository_path_identity(&link).unwrap(),
        link_commit.identity
    );
    assert_eq!(
        repository_file_identity(&link_commit.handle).unwrap(),
        link_commit.identity
    );
}

#[cfg(unix)]
#[test]
fn portable_planned_files_reject_non_unicode_components() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let mut path = PathBuf::from("nested");
    path.push(OsString::from_vec(b"bad-\xff-name.txt".to_vec()));

    let error = validate_portable_planned_file_collisions([&path])
        .unwrap_err()
        .to_string();

    assert!(error.contains("valid Unicode"), "{error}");
    validate_portable_planned_file_collisions([Path::new("nested/Zażółć.txt")]).unwrap();
}

#[test]
fn atomic_noreplace_capability_probe_uses_the_destination_filesystem_and_cleans_up() {
    let parent = tempdir().unwrap();

    ensure_atomic_noreplace_publication_supported(parent.path()).unwrap();

    let leftovers = fs::read_dir(parent.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect::<Vec<_>>();
    assert!(
        leftovers.is_empty(),
        "capability probe leaked: {leftovers:?}"
    );
}

#[test]
fn unsupported_atomic_noreplace_probe_preserves_its_unmodified_artifact() {
    let parent = tempdir().unwrap();

    let error = ensure_atomic_noreplace_publication_supported_with(
        parent.path(),
        |_source, _destination| {
            Err(io::Error::new(
                ErrorKind::Unsupported,
                "injected unsupported rename",
            ))
        },
    )
    .unwrap_err();

    let message = format!("{error:#}");
    assert!(
        message.contains("atomic no-replace directory rename"),
        "{message}"
    );
    assert!(
        message.contains("preserving the capability probe"),
        "{message}"
    );
    let probes = fs::read_dir(parent.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    assert_eq!(probes.len(), 1, "unexpected probe artifacts: {probes:?}");
    assert!(
        probes[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with(".jig-noreplace-probe-")
    );
    assert!(probes[0].join("source").is_dir());
    assert!(probes[0].join("occupied-destination").is_dir());
    assert!(!probes[0].join("published-destination").exists());
}

#[test]
fn repository_relative_ancestor_validation_allows_directories_and_missing_ancestors() {
    let root = tempdir().unwrap();
    fs::create_dir(root.path().join("existing")).unwrap();

    validate_repository_relative_ancestors(root.path(), Path::new("existing/file")).unwrap();
    validate_repository_relative_ancestors(root.path(), Path::new("missing/deep/file")).unwrap();
}

#[test]
fn repository_relative_ancestor_validation_rejects_escaping_paths() {
    let root = tempdir().unwrap();

    for relative in [Path::new("../outside"), root.path()] {
        let error = validate_repository_relative_ancestors(root.path(), relative)
            .unwrap_err()
            .to_string();
        assert!(error.contains("contained relative path"), "{error}");
    }
}

#[test]
fn repository_relative_path_validation_rejects_reserved_git_metadata_aliases() {
    for relative in [
        ".git",
        "vendor/.GiT/config",
        ".g\u{200c}it/config",
        "\u{feff}.G\u{202e}i\u{206a}T/config",
    ] {
        let error = validate_no_reserved_git_metadata_components(Path::new(relative))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("reserved Git metadata component"),
            "{relative}: {error}"
        );
        assert!(error.contains(relative), "{relative}: {error}");
    }
}

#[test]
fn repository_relative_path_validation_allows_git_near_misses() {
    for relative in [
        ".github/workflows/check.yml",
        ".gitignore",
        ".gitkeep",
        "git/config",
        ".git .config",
        ".git\u{a0}",
        ".git\u{200b}",
        ".gi\u{200b}t",
        ".git\u{2029}",
        ".git\u{2060}",
        ".git\u{2069}",
        ".g\u{200c}itx",
    ] {
        validate_no_reserved_git_metadata_components(Path::new(relative)).unwrap();
    }
}

#[test]
fn repository_relative_path_validation_ignores_only_git_hfs_codepoints() {
    for ignored in [
        '\u{200c}', '\u{200d}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}',
        '\u{202d}', '\u{202e}', '\u{206a}', '\u{206b}', '\u{206c}', '\u{206d}', '\u{206e}',
        '\u{206f}', '\u{feff}',
    ] {
        let relative = format!(".g{ignored}it/config");
        validate_no_reserved_git_metadata_components(Path::new(&relative)).unwrap_err();
    }
}

#[test]
fn repository_relative_ancestor_validation_rejects_non_directory_ancestors() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("blocking"), "file").unwrap();

    let error = validate_repository_relative_ancestors(root.path(), Path::new("blocking/file"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("is not a directory"), "{error}");
}

#[cfg(unix)]
#[test]
fn repository_relative_ancestor_validation_rejects_symlink_ancestors() {
    use std::os::unix::fs::symlink;

    let root = tempdir().unwrap();
    fs::create_dir(root.path().join("target")).unwrap();
    symlink("target", root.path().join("linked")).unwrap();

    let error = validate_repository_relative_ancestors(root.path(), Path::new("linked/file"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("is a symlink"), "{error}");
}

#[test]
fn repository_relative_ancestor_validation_requires_a_real_directory_root() {
    let parent = tempdir().unwrap();
    let file_root = parent.path().join("file-root");
    fs::write(&file_root, "file").unwrap();

    let error = validate_repository_relative_ancestors(&file_root, Path::new("child"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("real directory"), "{error}");
}

#[test]
fn repository_relative_file_leaf_validation_classifies_files_and_missing_paths() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("file"), "contents").unwrap();

    assert_eq!(
        validate_repository_relative_file_leaf(root.path(), Path::new("file")).unwrap(),
        RepositoryFileLeaf::RegularFile
    );
    assert_eq!(
        validate_repository_relative_file_leaf(root.path(), Path::new("missing")).unwrap(),
        RepositoryFileLeaf::Missing
    );
}

#[test]
fn repository_relative_file_leaf_validation_rejects_directories() {
    let root = tempdir().unwrap();
    fs::create_dir(root.path().join("directory")).unwrap();

    let error = validate_repository_relative_file_leaf(root.path(), Path::new("directory"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("destination leaf"), "{error}");
    assert!(error.contains("is a directory"), "{error}");
}

#[cfg(unix)]
#[test]
fn repository_relative_file_leaf_validation_accepts_leaf_symlinks() {
    use std::os::unix::fs::symlink;

    let root = tempdir().unwrap();
    symlink("target", root.path().join("linked")).unwrap();

    assert_eq!(
        validate_repository_relative_file_leaf(root.path(), Path::new("linked")).unwrap(),
        RepositoryFileLeaf::Symlink
    );
}

#[cfg(unix)]
#[test]
fn repository_relative_ancestor_validation_rejects_a_symlink_root() {
    use std::os::unix::fs::symlink;

    let parent = tempdir().unwrap();
    fs::create_dir(parent.path().join("real-root")).unwrap();
    let root = parent.path().join("root");
    symlink("real-root", &root).unwrap();

    let error = validate_repository_relative_ancestors(&root, Path::new("child"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("real directory"), "{error}");
}
