//! Atomic publication of generated files, rendered copies and symlinks.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Component, Path};

use anyhow::{Context, Result, bail};
use tempfile::Builder as TempFileBuilder;

use super::identity::{repository_file_fingerprint, repository_symlink_handle_at};
use super::{
    RepositoryEntryIdentity, RepositoryFileCommit, RepositoryFileLeaf, RepositorySymlinkCommit,
    rename_entry_noreplace, repository_metadata_is_real_directory, repository_path_identity,
    repository_symlink_commit_at, validate_repository_regular_file_leaf,
    validate_repository_relative_ancestors, validate_repository_relative_file_leaf,
};

pub fn write_repository_file_atomic(
    root: &Path,
    relative: &Path,
    bytes: &[u8],
    expected_leaf: RepositoryFileLeaf,
) -> Result<RepositoryFileCommit> {
    FileDestination::Direct(expected_leaf).write_bytes(root, relative, bytes, None, || Ok(()))
}

pub fn write_repository_file_atomic_guarded(
    root: &Path,
    relative: &Path,
    bytes: &[u8],
    desired_permissions: Option<fs::Permissions>,
    temporary_directory: &Path,
    validate_boundary: impl FnMut() -> Result<()>,
) -> Result<RepositoryFileCommit> {
    FileDestination::Guarded(temporary_directory).write_bytes(
        root,
        relative,
        bytes,
        desired_permissions,
        validate_boundary,
    )
}

pub fn write_repository_file_atomic_staged(
    root: &Path,
    relative: &Path,
    bytes: &[u8],
    expected_leaf: RepositoryFileLeaf,
    validate_boundary: impl FnMut() -> Result<()>,
) -> Result<RepositoryFileCommit> {
    FileDestination::Staged(expected_leaf).write_bytes(
        root,
        relative,
        bytes,
        None,
        validate_boundary,
    )
}

pub fn copy_repository_regular_file_atomic_with_permissions(
    root: &Path,
    relative: &Path,
    source: &Path,
    permissions: fs::Permissions,
    expected_leaf: RepositoryFileLeaf,
) -> Result<RepositoryFileCommit> {
    FileDestination::Direct(expected_leaf).copy_rendered(
        root,
        relative,
        source,
        permissions,
        || Ok(()),
    )
}

pub fn copy_repository_regular_file_atomic_with_permissions_guarded(
    root: &Path,
    relative: &Path,
    source: &Path,
    permissions: fs::Permissions,
    temporary_directory: &Path,
    validate_boundary: impl FnMut() -> Result<()>,
) -> Result<RepositoryFileCommit> {
    FileDestination::Guarded(temporary_directory).copy_rendered(
        root,
        relative,
        source,
        permissions,
        validate_boundary,
    )
}

pub fn copy_repository_regular_file_atomic_with_permissions_staged(
    root: &Path,
    relative: &Path,
    source: &Path,
    permissions: fs::Permissions,
    expected_leaf: RepositoryFileLeaf,
    validate_boundary: impl FnMut() -> Result<()>,
) -> Result<RepositoryFileCommit> {
    FileDestination::Staged(expected_leaf).copy_rendered(
        root,
        relative,
        source,
        permissions,
        validate_boundary,
    )
}

/// Only direct writes create parents. Guarded writes use the caller's staging
/// directory and may only create a missing file.
enum FileDestination<'a> {
    Direct(RepositoryFileLeaf),
    Guarded(&'a Path),
    Staged(RepositoryFileLeaf),
}

impl FileDestination<'_> {
    fn write_bytes(
        self,
        root: &Path,
        relative: &Path,
        bytes: &[u8],
        desired_permissions: Option<fs::Permissions>,
        validate_boundary: impl FnMut() -> Result<()>,
    ) -> Result<RepositoryFileCommit> {
        self.publish(
            root,
            relative,
            FilePolicy::Generated(desired_permissions),
            validate_boundary,
            |temp, path| {
                temp.write_all(bytes).with_context(|| {
                    format!("Failed to write temporary file for {}", path.display())
                })
            },
        )
    }

    fn copy_rendered(
        self,
        root: &Path,
        relative: &Path,
        source: &Path,
        permissions: fs::Permissions,
        validate_boundary: impl FnMut() -> Result<()>,
    ) -> Result<RepositoryFileCommit> {
        self.publish(
            root,
            relative,
            FilePolicy::Rendered(permissions),
            validate_boundary,
            |temp, path| {
                let mut source = File::open(source).with_context(|| {
                    format!("Failed to open rendered file {}", source.display())
                })?;
                io::copy(&mut source, temp).with_context(|| {
                    format!(
                        "Failed to copy rendered file into temporary file for {}",
                        path.display()
                    )
                })?;
                Ok(())
            },
        )
    }

    fn publish(
        self,
        root: &Path,
        relative: &Path,
        policy: FilePolicy,
        mut validate_boundary: impl FnMut() -> Result<()>,
        write_contents: impl FnOnce(&mut File, &Path) -> Result<()>,
    ) -> Result<RepositoryFileCommit> {
        let expected_leaf = match self {
            Self::Direct(leaf) | Self::Staged(leaf) => leaf,
            Self::Guarded(_) => RepositoryFileLeaf::Missing,
        };
        let (desired_permissions, allow_symlink_replacement) = match policy {
            FilePolicy::Generated(permissions) => (permissions, false),
            FilePolicy::Rendered(permissions) => (Some(permissions), true),
        };
        if expected_leaf == RepositoryFileLeaf::Symlink && !allow_symlink_replacement {
            bail!(
                "Unsafe repository path {}: generated files cannot replace symlinks",
                relative.display()
            );
        }
        let validate_leaf = || {
            if allow_symlink_replacement {
                validate_repository_relative_file_leaf(root, relative)
            } else {
                validate_repository_regular_file_leaf(root, relative)
            }
        };
        let verify_expected_leaf = || -> Result<()> {
            if validate_leaf()? != expected_leaf {
                bail!(
                    "Repository file changed before it could be written: {}",
                    root.join(relative).display()
                );
            }
            Ok(())
        };
        verify_expected_leaf()?;

        if matches!(self, Self::Direct(_)) {
            create_repository_parent_directories(root, relative)?;
        } else {
            validate_repository_relative_ancestors(root, relative)?;
        }
        verify_expected_leaf()?;

        let path = root.join(relative);
        let parent = path
            .parent()
            .with_context(|| format!("Repository file has no parent: {}", path.display()))?;
        let existing_permissions = match expected_leaf {
            RepositoryFileLeaf::Missing | RepositoryFileLeaf::Symlink => None,
            RepositoryFileLeaf::RegularFile => {
                let metadata = fs::symlink_metadata(&path)
                    .with_context(|| format!("Failed to stat {}", path.display()))?;
                if !metadata.is_file() || metadata.file_type().is_symlink() {
                    bail!(
                        "Repository file changed before it could be written: {}",
                        path.display()
                    );
                }
                Some(metadata.permissions())
            }
        };
        let final_permissions = desired_permissions.or(existing_permissions);

        validate_boundary()?;
        let mut builder = TempFileBuilder::new();
        builder.prefix(".jig-write-").suffix(".tmp");
        #[cfg(unix)]
        if final_permissions.is_none() {
            use std::os::unix::fs::PermissionsExt;

            builder.permissions(fs::Permissions::from_mode(0o666));
        }
        let temporary_directory = match self {
            Self::Guarded(directory) => directory,
            Self::Direct(_) | Self::Staged(_) => parent,
        };
        let mut temp = builder
            .tempfile_in(temporary_directory)
            .with_context(|| format!("Failed to create temporary file in {}", parent.display()))?;
        if let Some(permissions) = final_permissions {
            temp.as_file()
                .set_permissions(permissions)
                .with_context(|| {
                    format!("Failed to preserve permissions for {}", path.display())
                })?;
        }
        write_contents(temp.as_file_mut(), &path)?;
        temp.as_file()
            .sync_all()
            .with_context(|| format!("Failed to sync temporary file for {}", path.display()))?;

        let fingerprint = repository_file_fingerprint(temp.as_file_mut()).with_context(|| {
            format!(
                "Failed to identify completed temporary file for {}",
                path.display()
            )
        })?;

        validate_boundary()?;

        if validate_leaf()? != expected_leaf {
            bail!(
                "Repository file changed while it was being written: {}",
                path.display()
            );
        }
        let published = match expected_leaf {
            RepositoryFileLeaf::Missing => temp
                .persist_noclobber(&path)
                .map_err(|error| error.error)
                .with_context(|| format!("Failed to create {}", path.display())),
            RepositoryFileLeaf::RegularFile | RepositoryFileLeaf::Symlink => temp
                .persist(&path)
                .map_err(|error| error.error)
                .with_context(|| format!("Failed to replace {}", path.display())),
        }?;
        Ok(fingerprint.into_commit(published))
    }
}

/// Rendered files carry permissions from the template and can replace a
/// known symlink. Generated bytes must never replace one.
enum FilePolicy {
    Generated(Option<fs::Permissions>),
    Rendered(fs::Permissions),
}

pub fn copy_repository_symlink_atomic(
    root: &Path,
    relative: &Path,
    source: &Path,
) -> Result<RepositorySymlinkCommit> {
    copy_repository_symlink_atomic_with(root, relative, source, true, None, || Ok(()))
}

pub fn copy_repository_symlink_atomic_guarded(
    root: &Path,
    relative: &Path,
    source: &Path,
    temporary_directory: &Path,
    mut validate_boundary: impl FnMut() -> Result<()>,
) -> Result<RepositorySymlinkCommit> {
    copy_repository_symlink_atomic_with(
        root,
        relative,
        source,
        false,
        Some(temporary_directory),
        &mut validate_boundary,
    )
}

pub fn copy_repository_symlink_atomic_staged(
    root: &Path,
    relative: &Path,
    source: &Path,
    mut validate_boundary: impl FnMut() -> Result<()>,
) -> Result<RepositorySymlinkCommit> {
    copy_repository_symlink_atomic_with(root, relative, source, false, None, &mut validate_boundary)
}

fn copy_repository_symlink_atomic_with(
    root: &Path,
    relative: &Path,
    source: &Path,
    create_parents: bool,
    temporary_directory: Option<&Path>,
    mut validate_boundary: impl FnMut() -> Result<()>,
) -> Result<RepositorySymlinkCommit> {
    if validate_repository_relative_file_leaf(root, relative)? != RepositoryFileLeaf::Missing {
        bail!(
            "Repository symlink destination must be missing before publication: {}",
            root.join(relative).display()
        );
    }
    if create_parents {
        create_repository_parent_directories(root, relative)?;
    } else {
        validate_repository_relative_ancestors(root, relative)?;
    }
    let source_commit = repository_symlink_commit_at(source)
        .with_context(|| format!("Failed to retain rendered symlink {}", source.display()))?;
    let target = source_commit.target.clone();
    let target_is_directory = source_commit.target_is_directory;
    let destination = root.join(relative);
    let destination_parent = destination.parent().with_context(|| {
        format!(
            "Repository symlink has no parent: {}",
            destination.display()
        )
    })?;
    let name = destination
        .file_name()
        .with_context(|| format!("Repository symlink has no name: {}", destination.display()))?
        .to_string_lossy();
    validate_boundary()?;
    let mut temporary = None;
    for index in 0_u32..1024 {
        let candidate = temporary_directory
            .unwrap_or(destination_parent)
            .join(format!(".{name}.jig-link-{}-{index}", std::process::id()));
        match fs::symlink_metadata(&candidate) {
            Err(error) if error.kind() == ErrorKind::NotFound => {
                temporary = Some(candidate);
                break;
            }
            Ok(_) => {}
            Err(error) => {
                return Err(error).with_context(|| {
                    format!(
                        "Failed to inspect temporary symlink {}",
                        candidate.display()
                    )
                });
            }
        }
    }
    let temporary = temporary.context("Failed to allocate a unique temporary symlink path")?;
    create_repository_symlink(&target, &temporary, target_is_directory)?;
    let (identity, handle) = match repository_symlink_handle_at(&temporary) {
        Ok(commit) => commit,
        Err(primary) => {
            return Err(cleanup_temporary_symlink_without_identity(
                &temporary, primary,
            ));
        }
    };
    if let Err(primary) = validate_boundary() {
        return Err(cleanup_temporary_symlink(&temporary, &identity, primary));
    }
    match validate_repository_relative_file_leaf(root, relative) {
        Ok(RepositoryFileLeaf::Missing) => {}
        Ok(_) => {
            let primary = anyhow::anyhow!(
                "Repository symlink destination appeared concurrently: {}",
                destination.display()
            );
            return Err(cleanup_temporary_symlink(&temporary, &identity, primary));
        }
        Err(primary) => {
            return Err(cleanup_temporary_symlink(&temporary, &identity, primary));
        }
    }
    if let Err(error) = rename_entry_noreplace(&temporary, &destination) {
        let primary = anyhow::Error::new(error).context(format!(
            "Failed to publish symlink {}",
            destination.display()
        ));
        return Err(cleanup_temporary_symlink(&temporary, &identity, primary));
    }
    Ok(RepositorySymlinkCommit {
        identity,
        target,
        target_is_directory,
        handle,
    })
}

fn cleanup_temporary_symlink(
    temporary: &Path,
    expected_identity: &RepositoryEntryIdentity,
    primary: anyhow::Error,
) -> anyhow::Error {
    cleanup_temporary_symlink_with(temporary, expected_identity, primary, |_| {})
}

fn cleanup_temporary_symlink_with(
    temporary: &Path,
    expected_identity: &RepositoryEntryIdentity,
    primary: anyhow::Error,
    before_quarantine_identity_check: impl FnOnce(&Path),
) -> anyhow::Error {
    let Some(parent) = temporary.parent() else {
        return anyhow::anyhow!(
            "{primary:#}\nTemporary symlink has no parent for safe cleanup: {}",
            temporary.display()
        );
    };
    let name = temporary
        .file_name()
        .unwrap_or_else(|| std::ffi::OsStr::new("jig-link"))
        .to_string_lossy();
    let mut quarantine = None;
    for index in 0_u32..1024 {
        let candidate = parent.join(format!(
            ".{name}.jig-link-cleanup-{}-{index}",
            std::process::id()
        ));
        match rename_entry_noreplace(temporary, &candidate) {
            Ok(()) => {
                quarantine = Some(candidate);
                break;
            }
            Err(error) => match fs::symlink_metadata(&candidate) {
                Ok(_) => {}
                Err(inspect_error) if inspect_error.kind() == ErrorKind::NotFound => {
                    return if error.kind() == ErrorKind::NotFound {
                        primary
                    } else {
                        anyhow::anyhow!(
                            "{primary:#}\nCould not quarantine temporary symlink {} for safe cleanup; preserving it: {error}",
                            temporary.display()
                        )
                    };
                }
                Err(inspect_error) => {
                    return anyhow::anyhow!(
                        "{primary:#}\nCould not inspect temporary symlink cleanup candidate {} after rename failed ({error}); preserving {}: {inspect_error}",
                        candidate.display(),
                        temporary.display()
                    );
                }
            },
        }
    }
    let Some(quarantine) = quarantine else {
        return anyhow::anyhow!(
            "{primary:#}\nCould not allocate an uncontended cleanup quarantine for temporary symlink {}; preserving it",
            temporary.display()
        );
    };

    before_quarantine_identity_check(&quarantine);
    match repository_path_identity(&quarantine) {
        Ok(identity) if &identity == expected_identity => match fs::remove_file(&quarantine) {
            Ok(()) => primary,
            Err(cleanup) => anyhow::anyhow!(
                "{primary:#}\nAdditionally failed to remove quarantined temporary symlink {}; it remains available for recovery: {cleanup}",
                quarantine.display()
            ),
        },
        Ok(_) => restore_changed_temporary_symlink(
            &quarantine,
            temporary,
            anyhow::anyhow!(
                "{primary:#}\nTemporary symlink changed before cleanup; refusing to unlink the replacement {}",
                quarantine.display()
            ),
        ),
        Err(error)
            if error
                .downcast_ref::<io::Error>()
                .is_some_and(|error| error.kind() == ErrorKind::NotFound) =>
        {
            primary
        }
        Err(cleanup) => anyhow::anyhow!(
            "{primary:#}\nAdditionally failed to identify quarantined temporary symlink {} for cleanup; preserving it: {cleanup:#}",
            quarantine.display()
        ),
    }
}

fn restore_changed_temporary_symlink(
    quarantine: &Path,
    temporary: &Path,
    primary: anyhow::Error,
) -> anyhow::Error {
    match rename_entry_noreplace(quarantine, temporary) {
        Ok(()) => anyhow::anyhow!(
            "{primary:#}\nRestored the changed entry to {}",
            temporary.display()
        ),
        Err(error) => anyhow::anyhow!(
            "{primary:#}\nPreserved the changed entry at {} because {} became occupied: {error}",
            quarantine.display(),
            temporary.display()
        ),
    }
}

fn cleanup_temporary_symlink_without_identity(
    temporary: &Path,
    primary: anyhow::Error,
) -> anyhow::Error {
    // Without a stable identity it is unsafe to unlink this name: a watcher
    // may already have substituted a foreign entry. Surface its recovery path.
    anyhow::anyhow!(
        "{primary:#}\nCould not prove ownership of temporary symlink {}; preserving it for manual recovery",
        temporary.display()
    )
}

#[cfg(unix)]
fn create_repository_symlink(target: &Path, link: &Path, _target_is_directory: bool) -> Result<()> {
    std::os::unix::fs::symlink(target, link)
        .with_context(|| format!("Failed to create temporary symlink {}", link.display()))
}

#[cfg(not(unix))]
fn create_repository_symlink(
    _target: &Path,
    link: &Path,
    _target_is_directory: bool,
) -> Result<()> {
    bail!(
        "Creating repository symlinks is unsupported: {}",
        link.display()
    )
}

fn create_repository_parent_directories(root: &Path, relative: &Path) -> Result<()> {
    validate_repository_relative_ancestors(root, relative)?;
    let mut current = root.to_path_buf();
    if let Some(parent) = relative.parent() {
        for component in parent.components() {
            let Component::Normal(component) = component else {
                unreachable!("repository-relative components were validated above");
            };
            current.push(component);
            match fs::symlink_metadata(&current) {
                Ok(metadata) if repository_metadata_is_real_directory(&metadata) => {}
                Ok(metadata) if metadata.file_type().is_symlink() => bail!(
                    "Unsafe repository path {}: ancestor {} is a symlink",
                    relative.display(),
                    current.display()
                ),
                Ok(_) => bail!(
                    "Unsafe repository path {}: ancestor {} is not a directory",
                    relative.display(),
                    current.display()
                ),
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    match fs::create_dir(&current) {
                        Ok(()) => {}
                        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                        Err(error) => {
                            return Err(error).with_context(|| {
                                format!("Failed to create {}", current.display())
                            });
                        }
                    }
                    let metadata = fs::symlink_metadata(&current)
                        .with_context(|| format!("Failed to stat {}", current.display()))?;
                    if !repository_metadata_is_real_directory(&metadata) {
                        bail!(
                            "Unsafe repository path {}: newly created ancestor {} is not a real directory",
                            relative.display(),
                            current.display()
                        );
                    }
                }
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("Failed to stat {}", current.display()));
                }
            }
        }
    }
    validate_repository_relative_ancestors(root, relative)
}

#[cfg(test)]
mod tests;
