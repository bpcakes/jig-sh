//! Repository path validation, destination resolution and no-replace publication support.

use std::env;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use tempfile::Builder as TempFileBuilder;

mod identity;
mod publication;

pub use identity::{
    RepositoryDirectoryCommit, RepositoryEntryIdentity, RepositoryFileCommit,
    RepositorySymlinkCommit, read_repository_regular_file, read_repository_regular_file_bytes,
    repository_directory_commit_at, repository_directory_commit_matches_path,
    repository_file_commit_matches_path, repository_file_commits_match,
    repository_file_fingerprint_at, repository_file_identity, repository_path_identity,
    repository_paths_same_filesystem, repository_permission_identity, repository_symlink_commit_at,
};
pub use publication::{
    copy_repository_regular_file_atomic_with_permissions,
    copy_repository_regular_file_atomic_with_permissions_guarded,
    copy_repository_regular_file_atomic_with_permissions_staged, copy_repository_symlink_atomic,
    copy_repository_symlink_atomic_guarded, copy_repository_symlink_atomic_staged,
    write_repository_file_atomic, write_repository_file_atomic_guarded,
    write_repository_file_atomic_staged,
};

pub const INVOCATION_CWD_ENV: &str = "JIG_INVOKE_CWD";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RepositoryFileLeaf {
    Missing,
    RegularFile,
    Symlink,
}

pub fn validate_portable_planned_file_collisions<I, P>(paths: I) -> Result<()>
where
    I: IntoIterator<Item = P>,
    P: AsRef<Path>,
{
    let mut planned = paths
        .into_iter()
        .map(|path| {
            let original = path.as_ref().to_path_buf();
            let components = portable_planned_file_components(&original)?;
            Ok((original, components))
        })
        .collect::<Result<Vec<_>>>()?;

    planned.sort_unstable_by(|left, right| left.1.cmp(&right.1));
    for adjacent in planned.windows(2) {
        let (left_path, left_components) = &adjacent[0];
        let (right_path, right_components) = &adjacent[1];
        if component_prefix(left_components, right_components) {
            bail!(
                "Portable planned repository file collision between {} and {}: generated file paths must not be equal ignoring ASCII case, and neither file may be an ancestor of another",
                left_path.display(),
                right_path.display()
            );
        }
    }

    Ok(())
}

fn portable_planned_file_components(path: &Path) -> Result<Vec<Vec<u8>>> {
    if path.is_absolute() {
        bail!(
            "Planned repository file path must be relative: {}",
            path.display()
        );
    }

    let components = path
        .components()
        .map(|component| {
            let Component::Normal(component) = component else {
                bail!(
                    "Planned repository file path must contain only normal relative components: {}",
                    path.display()
                );
            };
            let Some(component_text) = component.to_str() else {
                bail!(
                    "Planned repository file path is not portable because every component must be valid Unicode: {}",
                    path.display()
                );
            };
            let normalized = component_text
                .as_bytes()
                .iter()
                .map(u8::to_ascii_lowercase)
                .collect::<Vec<_>>();
            Ok(normalized)
        })
        .collect::<Result<Vec<_>>>()?;
    if components.is_empty() {
        bail!("Planned repository file path cannot be empty");
    }
    Ok(components)
}

fn component_prefix(prefix: &[Vec<u8>], path: &[Vec<u8>]) -> bool {
    prefix.len() <= path.len() && prefix.iter().zip(path).all(|(left, right)| left == right)
}

pub fn validate_repository_regular_file_leaf(
    root: &Path,
    relative: &Path,
) -> Result<RepositoryFileLeaf> {
    match validate_repository_relative_file_leaf(root, relative)? {
        RepositoryFileLeaf::Symlink => bail!(
            "Unsafe repository path {}: destination leaf {} is a symlink; generated files must be missing or regular files",
            relative.display(),
            root.join(relative).display()
        ),
        leaf => Ok(leaf),
    }
}

fn repository_metadata_is_real_directory(metadata: &fs::Metadata) -> bool {
    metadata.is_dir() && !metadata.file_type().is_symlink()
}

pub fn repository_metadata_is_real_regular_file(metadata: &fs::Metadata) -> bool {
    metadata.is_file() && !metadata.file_type().is_symlink()
}

pub fn validate_no_reserved_git_metadata_components(relative: &Path) -> Result<()> {
    if let Some(component) = reserved_git_metadata_component(relative) {
        bail!(
            "Unsafe repository path {}: component {component:?} aliases the reserved Git metadata component \".git\" under Git's HFS path rules",
            relative.display()
        );
    }
    Ok(())
}

fn reserved_git_metadata_component(relative: &Path) -> Option<&str> {
    relative.components().find_map(|component| {
        let Component::Normal(component) = component else {
            return None;
        };
        let component = component.to_str()?;
        jig_context::is_reserved_git_metadata_component(component).then_some(component)
    })
}

pub fn validate_repository_relative_ancestors(root: &Path, relative: &Path) -> Result<()> {
    if relative.is_absolute()
        || relative
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        bail!(
            "Repository path must be a contained relative path: {}",
            relative.display()
        );
    }
    validate_no_reserved_git_metadata_components(relative)?;

    let root_metadata = fs::symlink_metadata(root)
        .with_context(|| format!("Failed to stat repository root {}", root.display()))?;
    if !repository_metadata_is_real_directory(&root_metadata) {
        bail!(
            "Repository root must be a real directory, not a symlink or non-directory: {}",
            root.display()
        );
    }

    let destination = root.join(relative);
    if !destination.starts_with(root) {
        bail!(
            "Repository path escapes root {}: {}",
            root.display(),
            relative.display()
        );
    }

    let mut ancestor = root.to_path_buf();
    if let Some(parent) = relative.parent() {
        for component in parent.components() {
            let Component::Normal(component) = component else {
                unreachable!("relative path components were validated above");
            };
            ancestor.push(component);
            let metadata = match fs::symlink_metadata(&ancestor) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("Failed to stat {}", ancestor.display()));
                }
            };
            if metadata.file_type().is_symlink() {
                bail!(
                    "Unsafe repository path {}: ancestor {} is a symlink",
                    relative.display(),
                    ancestor.display()
                );
            }
            if !repository_metadata_is_real_directory(&metadata) {
                bail!(
                    "Unsafe repository path {}: ancestor {} is not a directory",
                    relative.display(),
                    ancestor.display()
                );
            }
        }
    }

    Ok(())
}

pub fn validate_repository_relative_file_leaf(
    root: &Path,
    relative: &Path,
) -> Result<RepositoryFileLeaf> {
    validate_repository_relative_ancestors(root, relative)?;

    let path = root.join(relative);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(RepositoryFileLeaf::Missing);
        }
        Err(error) => {
            return Err(error).with_context(|| format!("Failed to stat {}", path.display()));
        }
    };
    let file_type = metadata.file_type();
    if file_type.is_symlink() {
        return Ok(RepositoryFileLeaf::Symlink);
    }
    if file_type.is_file() {
        return Ok(RepositoryFileLeaf::RegularFile);
    }
    if file_type.is_dir() {
        bail!(
            "Unsafe repository path {}: destination leaf {} is a directory; managed paths must be missing, regular files, or symlinks",
            relative.display(),
            path.display()
        );
    }
    bail!(
        "Unsafe repository path {}: destination leaf {} has an unsupported file type; managed paths must be missing, regular files, or symlinks",
        relative.display(),
        path.display()
    )
}

pub fn absolute_path_from(path: &Path, base: &Path) -> Result<PathBuf> {
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    if resolved.exists() {
        fs::canonicalize(&resolved)
            .with_context(|| format!("Failed to canonicalize {}", resolved.display()))
    } else {
        Ok(resolved)
    }
}

pub fn split_existing_ancestor(destination: &Path) -> Result<(PathBuf, Vec<PathBuf>)> {
    let mut existing = destination.to_path_buf();
    let mut missing = Vec::new();
    loop {
        match fs::symlink_metadata(&existing) {
            Ok(_) => {
                let canonical = fs::canonicalize(&existing).with_context(|| {
                    format!(
                        "Failed to canonicalize existing init destination ancestor {}",
                        existing.display()
                    )
                })?;
                missing.reverse();
                return Ok((canonical, missing));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let name = existing.file_name().with_context(|| {
                    format!(
                        "Init destination has no existing ancestor: {}",
                        destination.display()
                    )
                })?;
                missing.push(PathBuf::from(name));
                existing = existing
                    .parent()
                    .with_context(|| {
                        format!(
                            "Init destination has no existing ancestor: {}",
                            destination.display()
                        )
                    })?
                    .to_path_buf();
            }
            Err(error) => {
                return Err(error).with_context(|| {
                    format!(
                        "Failed to inspect init destination ancestor {}",
                        existing.display()
                    )
                });
            }
        }
    }
}

pub fn resolve_init_destination(path: &Path, base: &Path) -> Result<PathBuf> {
    if path.as_os_str().is_empty() {
        bail!("Init destination must not be empty");
    }

    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                bail!(
                    "Init destination must not contain '..' path components: {}",
                    path.display()
                );
            }
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                normalized.push(component.as_os_str());
            }
        }
    }

    // `.` is the one useful destination whose normalized relative spelling is
    // empty. It deliberately means the invocation directory.
    let normalized = if normalized.as_os_str().is_empty() {
        base.to_path_buf()
    } else if normalized.is_absolute() {
        normalized
    } else {
        base.join(normalized)
    };
    if let Ok(metadata) = fs::symlink_metadata(&normalized)
        && metadata.file_type().is_symlink()
    {
        // Preserve the requested final leaf so destination validation can
        // reject it. Only symlink ancestors of a genuinely missing tail
        // are canonicalized below.
        return Ok(normalized);
    }
    let (existing, missing) = split_existing_ancestor(&normalized)?;
    let mut resolved = existing;
    for component in missing {
        resolved.push(component);
    }
    Ok(resolved)
}

// The shared publication boundary stays fallible for unsupported platforms.
#[allow(clippy::unnecessary_wraps)]
const fn ensure_atomic_noreplace_publication_supported_on_platform() -> Result<()> {
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "watchos",
        target_os = "visionos"
    ))]
    {
        Ok(())
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "watchos",
        target_os = "visionos"
    )))]
    {
        bail!("atomic no-replace init publication is unsupported on this platform")
    }
}

pub fn ensure_atomic_noreplace_publication_supported(parent: &Path) -> Result<()> {
    ensure_atomic_noreplace_publication_supported_on_platform()?;
    ensure_atomic_noreplace_publication_supported_with(parent, rename_entry_noreplace)
}

fn ensure_atomic_noreplace_publication_supported_with(
    parent: &Path,
    mut rename_noreplace: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_PROBE_CLEANUP: AtomicU64 = AtomicU64::new(0);

    let mut builder = TempFileBuilder::new();
    builder.prefix(".jig-noreplace-probe-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let probe = builder.tempdir_in(parent).with_context(|| {
        format!(
            "Failed to create an atomic-publication capability probe in {}",
            parent.display()
        )
    })?;
    let probe_path = probe.path().to_path_buf();
    let probe_identity = match repository_directory_commit_at(&probe_path) {
        Ok(identity) => identity,
        Err(primary) => {
            let preserved = probe.keep();
            bail!(
                "{primary:#}\nCould not prove ownership of the atomic-publication capability probe; preserving it at {}",
                preserved.display()
            );
        }
    };
    let source = probe_path.join("source");
    let occupied_destination = probe_path.join("occupied-destination");
    let published_destination = probe_path.join("published-destination");
    if let Err(primary) = fs::create_dir(&source).with_context(|| {
        format!(
            "Failed to prepare atomic-publication capability probe {}",
            source.display()
        )
    }) {
        let preserved = probe.keep();
        bail!(
            "{primary:#}\nPreserving the incomplete capability probe at {}",
            preserved.display()
        );
    }
    let source_identity = match repository_directory_commit_at(&source) {
        Ok(identity) => identity,
        Err(primary) => {
            let preserved = probe.keep();
            bail!(
                "{primary:#}\nCould not retain the atomic-publication source identity; preserving the probe at {}",
                preserved.display()
            );
        }
    };

    if let Err(primary) = fs::create_dir(&occupied_destination).with_context(|| {
        format!(
            "Failed to prepare occupied atomic-publication probe destination {}",
            occupied_destination.display()
        )
    }) {
        let preserved = probe.keep();
        bail!(
            "{primary:#}\nPreserving the incomplete capability probe at {}",
            preserved.display()
        );
    }
    let occupied_identity = match repository_directory_commit_at(&occupied_destination) {
        Ok(identity) => identity,
        Err(primary) => {
            let preserved = probe.keep();
            bail!(
                "{primary:#}\nCould not retain the occupied atomic-publication destination identity; preserving the probe at {}",
                preserved.display()
            );
        }
    };

    let collision_error = match rename_noreplace(&source, &occupied_destination) {
        Ok(()) => {
            let preserved = probe.keep();
            bail!(
                "The filesystem containing {} replaced an occupied directory during an operation that required atomic no-replace semantics; preserving the capability probe at {}",
                parent.display(),
                preserved.display()
            );
        }
        Err(error) => error,
    };
    let source_survived_collision =
        repository_directory_commit_matches_path(&source_identity, &source);
    let occupied_survived_collision =
        repository_directory_commit_matches_path(&occupied_identity, &occupied_destination);
    let probe_survived_collision =
        repository_directory_commit_matches_path(&probe_identity, &probe_path);
    if !source_survived_collision.unwrap_or(false)
        || !occupied_survived_collision.unwrap_or(false)
        || !probe_survived_collision.unwrap_or(false)
    {
        let preserved = probe.keep();
        bail!(
            "Atomic no-replace collision probing in {} returned {collision_error}, but did not preserve both directory identities; preserving the complete capability probe at {}",
            parent.display(),
            preserved.display()
        );
    }

    if let Err(error) = rename_noreplace(&source, &published_destination) {
        let preserved = probe.keep();
        bail!(
            "The filesystem containing {} does not provide the atomic no-replace directory rename required for transactional init: {error}. No repository output was written; preserving the capability probe at {} for manual recovery.",
            parent.display(),
            preserved.display()
        );
    }
    let probe_is_intact = repository_directory_commit_matches_path(&probe_identity, &probe_path);
    let destination_is_source =
        repository_directory_commit_matches_path(&source_identity, &published_destination);
    let occupied_is_intact =
        repository_directory_commit_matches_path(&occupied_identity, &occupied_destination);
    let source_is_absent = matches!(
        fs::symlink_metadata(&source),
        Err(error) if error.kind() == ErrorKind::NotFound
    );
    if !probe_is_intact.unwrap_or(false)
        || !destination_is_source.unwrap_or(false)
        || !occupied_is_intact.unwrap_or(false)
        || !source_is_absent
    {
        let preserved = probe.keep();
        bail!(
            "Atomic no-replace directory rename produced an unverifiable result in {}; preserving the complete capability probe at {}",
            parent.display(),
            preserved.display()
        );
    }
    drop((source_identity, occupied_identity));
    let cleanup_parent = probe_path.parent().unwrap_or(parent);
    let mut cleanup_path = None;
    for attempt in 0_u64..128 {
        let sequence = NEXT_PROBE_CLEANUP.fetch_add(1, Ordering::Relaxed);
        let candidate = cleanup_parent.join(format!(
            ".jig-noreplace-cleanup-{}-{sequence:x}-{attempt:x}",
            std::process::id()
        ));
        match rename_noreplace(&probe_path, &candidate) {
            Ok(()) => {
                cleanup_path = Some(candidate);
                break;
            }
            Err(error) => match fs::symlink_metadata(&candidate) {
                Ok(_) => {}
                Err(inspect_error) if inspect_error.kind() == ErrorKind::NotFound => {
                    let preserved = probe.keep();
                    bail!(
                        "Atomic-publication support was verified in {}, but the owned capability probe could not be quarantined for cleanup ({error}); preserving it at {}",
                        parent.display(),
                        preserved.display()
                    );
                }
                Err(inspect_error) => {
                    let preserved = probe.keep();
                    bail!(
                        "Atomic-publication support was verified in {}, but cleanup candidate {} could not be inspected after quarantine failed ({error}; {inspect_error}); preserving the probe at {}",
                        parent.display(),
                        candidate.display(),
                        preserved.display()
                    );
                }
            },
        }
    }
    let Some(cleanup_path) = cleanup_path else {
        let preserved = probe.keep();
        bail!(
            "Atomic-publication support was verified in {}, but no uncontended cleanup quarantine was available; preserving the capability probe at {}",
            parent.display(),
            preserved.display()
        );
    };
    let _ = probe.keep();
    if !repository_directory_commit_matches_path(&probe_identity, &cleanup_path)? {
        bail!(
            "Atomic-publication capability probe changed before cleanup; preserving its replacement at {}",
            cleanup_path.display()
        );
    }
    if let Err(error) = fs::remove_dir_all(&cleanup_path) {
        bail!(
            "Failed to remove the identity-checked atomic-publication capability probe {}; it remains available for recovery: {error}",
            cleanup_path.display()
        );
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn rename_entry_noreplace(source: &Path, destination: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let source = CString::new(source.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "source path contains NUL"))?;
    let destination = CString::new(destination.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "destination path contains NUL"))?;
    // SAFETY: both strings are NUL-terminated and live for the duration of the call.
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            destination.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } == 0
    {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "watchos",
    target_os = "visionos"
))]
pub fn rename_entry_noreplace(source: &Path, destination: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let source = CString::new(source.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "source path contains NUL"))?;
    let destination = CString::new(destination.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "destination path contains NUL"))?;
    // SAFETY: both strings are NUL-terminated and live for the duration of the call.
    if unsafe { libc::renamex_np(source.as_ptr(), destination.as_ptr(), libc::RENAME_EXCL) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "watchos",
    target_os = "visionos"
)))]
pub fn rename_entry_noreplace(_source: &Path, _destination: &Path) -> io::Result<()> {
    Err(io::Error::new(
        ErrorKind::Unsupported,
        "atomic no-replace init publication is unsupported on this platform",
    ))
}

pub fn bootstrap_invocation_cwd() -> Result<PathBuf> {
    let Some(value) = env::var_os(INVOCATION_CWD_ENV) else {
        let cwd = env::current_dir().context("Failed to resolve current directory")?;
        return fs::canonicalize(&cwd).with_context(|| {
            format!(
                "Failed to canonicalize current directory: {}",
                cwd.display()
            )
        });
    };

    let path = PathBuf::from(value);
    if !path.is_absolute() {
        bail!(
            "{INVOCATION_CWD_ENV} must be an absolute path: {}",
            path.display()
        );
    }
    if !path.is_dir() {
        bail!(
            "{INVOCATION_CWD_ENV} is not a directory: {}",
            path.display()
        );
    }
    fs::canonicalize(&path).with_context(|| {
        format!(
            "Failed to canonicalize {INVOCATION_CWD_ENV}: {}",
            path.display()
        )
    })
}

#[cfg(test)]
mod tests;
