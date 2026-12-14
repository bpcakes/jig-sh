use std::fs;
#[cfg(unix)]
use std::io::ErrorKind;
use std::io::Write;
use std::path::Path;

use anyhow::bail;
use tempfile::tempdir;

use super::{
    FileDestination, FilePolicy, RepositoryFileLeaf,
    copy_repository_regular_file_atomic_with_permissions_guarded,
};
#[cfg(unix)]
use super::{
    cleanup_temporary_symlink, cleanup_temporary_symlink_with,
    copy_repository_regular_file_atomic_with_permissions,
    copy_repository_regular_file_atomic_with_permissions_staged, repository_symlink_commit_at,
    write_repository_file_atomic_staged,
};

#[test]
fn atomic_repository_write_failure_leaves_the_existing_file_unchanged() {
    let root = tempdir().unwrap();
    let relative = Path::new("managed.txt");
    fs::write(root.path().join(relative), b"user contents\n").unwrap();

    let error = FileDestination::Direct(RepositoryFileLeaf::RegularFile)
        .publish(
            root.path(),
            relative,
            FilePolicy::Generated(None),
            || Ok(()),
            |temporary, _| {
                temporary.write_all(b"partial Jig contents\n")?;
                bail!("injected managed copy failure")
            },
        )
        .unwrap_err()
        .to_string();

    assert!(error.contains("injected managed copy failure"), "{error}");
    assert_eq!(
        fs::read(root.path().join(relative)).unwrap(),
        b"user contents\n"
    );
    assert!(fs::read_dir(root.path()).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".jig-write-")
    }));
}

#[cfg(unix)]
#[test]
fn atomic_rendered_copy_applies_rendered_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let root = tempdir().unwrap();
    let source_root = tempdir().unwrap();
    let relative = Path::new("scripts/jig");
    fs::create_dir(root.path().join("scripts")).unwrap();
    fs::write(root.path().join(relative), b"old\n").unwrap();
    fs::write(source_root.path().join("jig"), b"new\n").unwrap();
    fs::set_permissions(
        source_root.path().join("jig"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let permissions = fs::metadata(source_root.path().join("jig"))
        .unwrap()
        .permissions();

    copy_repository_regular_file_atomic_with_permissions(
        root.path(),
        relative,
        &source_root.path().join("jig"),
        permissions,
        RepositoryFileLeaf::RegularFile,
    )
    .unwrap();

    assert_eq!(fs::read(root.path().join(relative)).unwrap(), b"new\n");
    assert_eq!(
        fs::metadata(root.path().join(relative))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755
    );
}

#[test]
fn guarded_copy_preserves_a_file_created_during_staging() {
    let root = tempdir().unwrap();
    let staging = tempdir().unwrap();
    let source = root.path().join("source");
    let relative = Path::new("managed.txt");
    let destination = root.path().join(relative);
    fs::write(&source, b"rendered").unwrap();
    let mut checks = 0;
    let error = copy_repository_regular_file_atomic_with_permissions_guarded(
        root.path(),
        relative,
        &source,
        fs::metadata(&source).unwrap().permissions(),
        staging.path(),
        || {
            checks += 1;
            let mut files = fs::read_dir(staging.path())?;
            if checks == 1 {
                assert!(files.next().is_none());
            } else {
                let temp = files.next().unwrap()?;
                assert_eq!(fs::read(temp.path())?, b"rendered");
                fs::write(&destination, b"concurrent")?;
            }
            Ok(())
        },
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("changed while it was being written"),
        "{error}"
    );
    assert_eq!(checks, 2);
    assert_eq!(fs::read(destination).unwrap(), b"concurrent");
    assert_eq!(fs::read_dir(staging.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn only_a_rendered_copy_can_replace_a_known_symlink() {
    use std::os::unix::fs::symlink;

    let root = tempdir().unwrap();
    let source = root.path().join("source");
    let relative = Path::new("managed.txt");
    let original = root.path().join("original");
    fs::write(&source, b"rendered").unwrap();
    fs::write(&original, b"original").unwrap();
    symlink(&original, root.path().join(relative)).unwrap();

    let error = write_repository_file_atomic_staged(
        root.path(),
        relative,
        b"generated",
        RepositoryFileLeaf::Symlink,
        || Ok(()),
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("cannot replace symlinks"),
        "{error}"
    );
    assert_eq!(fs::read_link(root.path().join(relative)).unwrap(), original);

    copy_repository_regular_file_atomic_with_permissions_staged(
        root.path(),
        relative,
        &source,
        fs::metadata(&source).unwrap().permissions(),
        RepositoryFileLeaf::Symlink,
        || Ok(()),
    )
    .unwrap();
    assert_eq!(fs::read(root.path().join(relative)).unwrap(), b"rendered");
    assert_eq!(fs::read(original).unwrap(), b"original");
}

#[cfg(unix)]
#[test]
fn temporary_symlink_cleanup_quarantines_and_removes_the_retained_entry() {
    use std::os::unix::fs::symlink;

    let parent = tempdir().unwrap();
    let temporary = parent.path().join("temporary-link");
    symlink("owned-target", &temporary).unwrap();
    let commit = repository_symlink_commit_at(&temporary).unwrap();

    let error = cleanup_temporary_symlink(
        &temporary,
        &commit.identity,
        anyhow::anyhow!("injected publication failure"),
    );

    assert!(format!("{error:#}").contains("injected publication failure"));
    assert!(
        fs::symlink_metadata(&temporary).is_err_and(|error| error.kind() == ErrorKind::NotFound)
    );
    assert!(fs::read_dir(parent.path()).unwrap().next().is_none());
}

#[cfg(unix)]
#[test]
fn temporary_symlink_cleanup_preserves_a_foreign_quarantine_replacement() {
    use std::os::unix::fs::symlink;

    let parent = tempdir().unwrap();
    let temporary = parent.path().join("temporary-link");
    let displaced_owned = parent.path().join("displaced-owned-link");
    symlink("owned-target", &temporary).unwrap();
    let commit = repository_symlink_commit_at(&temporary).unwrap();

    let error = cleanup_temporary_symlink_with(
        &temporary,
        &commit.identity,
        anyhow::anyhow!("injected publication failure"),
        |quarantine| {
            fs::rename(quarantine, &displaced_owned).unwrap();
            symlink("foreign-target", quarantine).unwrap();
        },
    );

    let message = format!("{error:#}");
    assert!(
        message.contains("refusing to unlink the replacement"),
        "{message}"
    );
    assert!(message.contains("Restored the changed entry"), "{message}");
    assert_eq!(
        fs::read_link(&temporary).unwrap(),
        Path::new("foreign-target")
    );
    assert_eq!(
        fs::read_link(&displaced_owned).unwrap(),
        Path::new("owned-target")
    );
}
