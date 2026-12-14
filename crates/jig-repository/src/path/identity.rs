//! Retained handles and fingerprints for verifying repository entries.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use super::{
    RepositoryFileLeaf, repository_metadata_is_real_directory,
    repository_metadata_is_real_regular_file, validate_repository_regular_file_leaf,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepositoryEntryIdentity {
    platform: RepositoryEntryPlatformIdentity,
}

#[derive(Clone, Debug)]
pub struct RepositoryDirectoryCommit {
    pub identity: RepositoryEntryIdentity,
    // Retaining the directory handle prevents reuse of its device/inode
    // identity for the lifetime of the transaction.
    pub handle: Arc<File>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum RepositoryEntryPlatformIdentity {
    #[cfg(unix)]
    Unix { device: u64, inode: u64 },
    #[cfg(not(unix))]
    Unsupported,
}

#[derive(Clone, Debug)]
pub struct RepositoryFileCommit {
    pub identity: RepositoryEntryIdentity,
    pub content_length: u64,
    pub content_sha256: [u8; 32],
    pub permission_identity: u32,
    // Keeping the published inode open prevents identity reuse during the
    // transaction. Ownership still compares the complete fingerprint after
    // quarantine, so same-inode in-place writes are never accepted.
    pub handle: Arc<File>,
}

#[derive(Clone, Debug)]
pub struct RepositorySymlinkCommit {
    pub identity: RepositoryEntryIdentity,
    pub target: PathBuf,
    pub target_is_directory: bool,
    pub handle: Arc<File>,
}

pub fn read_repository_regular_file(root: &Path, relative: &Path) -> Result<String> {
    let contents = read_repository_regular_file_bytes(root, relative)?;
    String::from_utf8(contents)
        .with_context(|| format!("Failed to read {} as UTF-8", root.join(relative).display()))
}

pub fn read_repository_regular_file_bytes(root: &Path, relative: &Path) -> Result<Vec<u8>> {
    let mut file = open_verified_repository_regular_file(root, relative)?;
    let path = root.join(relative);
    let mut contents = Vec::new();
    file.read_to_end(&mut contents)
        .with_context(|| format!("Failed to read {}", path.display()))?;
    Ok(contents)
}

fn open_verified_repository_regular_file(root: &Path, relative: &Path) -> Result<File> {
    if validate_repository_regular_file_leaf(root, relative)? != RepositoryFileLeaf::RegularFile {
        bail!(
            "Repository file changed before it could be read: {}",
            root.join(relative).display()
        );
    }

    let path = root.join(relative);
    let file = open_file_no_follow(&path)?;
    let opened = file
        .metadata()
        .with_context(|| format!("Failed to inspect opened file {}", path.display()))?;
    if !opened.is_file() {
        bail!(
            "Repository file changed while it was being opened: {}",
            path.display()
        );
    }
    if validate_repository_regular_file_leaf(root, relative)? != RepositoryFileLeaf::RegularFile {
        bail!(
            "Repository file changed while it was being opened: {}",
            path.display()
        );
    }
    let verification = open_file_no_follow(&path)?;
    if !same_open_file_identity(&file, &verification)? {
        bail!(
            "Repository file changed while it was being opened: {}",
            path.display()
        );
    }

    Ok(file)
}

fn open_file_no_follow(path: &Path) -> Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        options.custom_flags(libc::O_NOFOLLOW);
    }
    options
        .open(path)
        .with_context(|| format!("Failed to open {} without following links", path.display()))
}

fn open_directory_no_follow(path: &Path) -> Result<File> {
    let metadata = fs::symlink_metadata(path)
        .with_context(|| format!("Failed to inspect directory {}", path.display()))?;
    if !repository_metadata_is_real_directory(&metadata) {
        bail!("Expected a real directory at {}", path.display());
    }

    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        options.custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW);
    }
    let directory = options.open(path).with_context(|| {
        format!(
            "Failed to open directory {} without following links",
            path.display()
        )
    })?;
    let opened = directory
        .metadata()
        .with_context(|| format!("Failed to inspect opened directory {}", path.display()))?;
    if !opened.is_dir() {
        bail!(
            "Directory changed while it was being opened: {}",
            path.display()
        );
    }
    Ok(directory)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn open_symlink_no_follow(path: &Path) -> Result<File> {
    use std::os::unix::fs::OpenOptionsExt;

    let mut options = fs::OpenOptions::new();
    options
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_NOFOLLOW);
    options
        .open(path)
        .with_context(|| format!("Failed to retain symlink handle {}", path.display()))
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "watchos",
    target_os = "visionos"
))]
fn open_symlink_no_follow(path: &Path) -> Result<File> {
    use std::os::unix::fs::OpenOptionsExt;

    let mut options = fs::OpenOptions::new();
    options.read(true).custom_flags(libc::O_SYMLINK);
    options
        .open(path)
        .with_context(|| format!("Failed to retain symlink handle {}", path.display()))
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
fn open_symlink_no_follow(path: &Path) -> Result<File> {
    bail!(
        "Retained symlink handles are unsupported on this platform: {}",
        path.display()
    )
}

pub(super) fn repository_symlink_handle_at(
    path: &Path,
) -> Result<(RepositoryEntryIdentity, Arc<File>)> {
    let metadata = fs::symlink_metadata(path)
        .with_context(|| format!("Failed to inspect symlink {}", path.display()))?;
    if !metadata.file_type().is_symlink() {
        bail!("Expected a symlink at {}", path.display());
    }
    let handle = open_symlink_no_follow(path)?;
    let identity = repository_file_identity(&handle)?;
    if repository_path_identity(path)? != identity {
        bail!(
            "Symlink changed while its retained identity was being verified: {}",
            path.display()
        );
    }
    Ok((identity, Arc::new(handle)))
}

pub fn repository_symlink_commit_at(path: &Path) -> Result<RepositorySymlinkCommit> {
    let (identity, handle) = repository_symlink_handle_at(path)?;
    let target = fs::read_link(path)
        .with_context(|| format!("Failed to read symlink {}", path.display()))?;
    let target_is_directory = repository_symlink_is_directory(&metadata_for_symlink(path)?);
    if repository_path_identity(path)? != identity
        || fs::read_link(path)
            .with_context(|| format!("Failed to reread symlink {}", path.display()))?
            != target
    {
        bail!(
            "Symlink changed while its target was being inspected: {}",
            path.display()
        );
    }
    Ok(RepositorySymlinkCommit {
        identity,
        target,
        target_is_directory,
        handle,
    })
}

fn metadata_for_symlink(path: &Path) -> Result<fs::Metadata> {
    fs::symlink_metadata(path)
        .with_context(|| format!("Failed to inspect symlink type {}", path.display()))
}

const fn repository_symlink_is_directory(_metadata: &fs::Metadata) -> bool {
    // Unix creation does not distinguish file and directory symlinks. Keeping
    // this generation property independent of the mutable target also makes
    // snapshot comparison stable for broken or concurrently changed targets.
    false
}

pub fn repository_directory_commit_at(path: &Path) -> Result<RepositoryDirectoryCommit> {
    let directory = open_directory_no_follow(path)?;
    let identity = repository_file_identity(&directory)?;
    if repository_path_identity(path)? != identity {
        bail!(
            "Directory changed while its retained identity was being verified: {}",
            path.display()
        );
    }
    Ok(RepositoryDirectoryCommit {
        identity,
        handle: Arc::new(directory),
    })
}

pub fn repository_directory_commit_matches_path(
    commit: &RepositoryDirectoryCommit,
    path: &Path,
) -> Result<bool> {
    let metadata = fs::symlink_metadata(path).with_context(|| {
        format!(
            "Failed to inspect retained directory path {}",
            path.display()
        )
    })?;
    Ok(repository_metadata_is_real_directory(&metadata)
        && repository_file_identity(&commit.handle)? == commit.identity
        && repository_path_identity(path)? == commit.identity)
}

pub(super) struct RepositoryFileFingerprint {
    identity: RepositoryEntryIdentity,
    content_length: u64,
    content_sha256: [u8; 32],
    permission_identity: u32,
}

impl RepositoryFileFingerprint {
    pub(super) fn into_commit(self, file: File) -> RepositoryFileCommit {
        RepositoryFileCommit {
            identity: self.identity,
            content_length: self.content_length,
            content_sha256: self.content_sha256,
            permission_identity: self.permission_identity,
            handle: Arc::new(file),
        }
    }
}

pub(super) fn repository_file_fingerprint(file: &mut File) -> Result<RepositoryFileFingerprint> {
    let metadata = file
        .metadata()
        .context("Failed to inspect repository file")?;
    let identity = repository_file_identity(file)?;
    let content_sha256 = hash_open_repository_file(file)?;
    let verification_sha256 = hash_open_repository_file(file)?;
    let after = file
        .metadata()
        .context("Failed to reinspect repository file after hashing")?;
    if content_sha256 != verification_sha256
        || metadata.len() != after.len()
        || repository_permission_identity(&metadata.permissions())
            != repository_permission_identity(&after.permissions())
        || metadata.modified().ok() != after.modified().ok()
    {
        bail!("Repository file changed while its stable fingerprint was being read");
    }
    Ok(RepositoryFileFingerprint {
        identity,
        content_length: metadata.len(),
        content_sha256,
        permission_identity: repository_permission_identity(&metadata.permissions()),
    })
}

fn hash_open_repository_file(file: &mut File) -> Result<[u8; 32]> {
    file.seek(SeekFrom::Start(0))
        .context("Failed to rewind repository file")?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024].into_boxed_slice();
    loop {
        let read = file
            .read(&mut buffer)
            .context("Failed to hash repository file")?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    Ok(digest.finalize().into())
}

pub fn repository_file_fingerprint_at(path: &Path) -> Result<RepositoryFileCommit> {
    let mut file = open_file_no_follow(path)?;
    let fingerprint = repository_file_fingerprint(&mut file)?;
    let path_identity = repository_path_identity(path)?;
    if path_identity != fingerprint.identity {
        bail!(
            "Repository file changed while its path identity was being verified: {}",
            path.display()
        );
    }
    Ok(fingerprint.into_commit(file))
}

pub fn repository_file_commits_match(
    left: &RepositoryFileCommit,
    right: &RepositoryFileCommit,
) -> bool {
    left.identity == right.identity
        && left.content_length == right.content_length
        && left.content_sha256 == right.content_sha256
        && left.permission_identity == right.permission_identity
}

pub fn repository_file_commit_matches_path(
    commit: &RepositoryFileCommit,
    path: &Path,
) -> Result<bool> {
    let metadata = fs::symlink_metadata(path)
        .with_context(|| format!("Failed to inspect retained file path {}", path.display()))?;
    if !repository_metadata_is_real_regular_file(&metadata) {
        return Ok(false);
    }
    let current = repository_file_fingerprint_at(path)?;
    Ok(repository_file_commits_match(commit, &current))
}

#[cfg(unix)]
fn same_open_file_identity(left: &File, right: &File) -> Result<bool> {
    Ok(repository_file_identity(left)? == repository_file_identity(right)?)
}

#[cfg(not(unix))]
fn same_open_file_identity(left: &File, right: &File) -> Result<bool> {
    let left = left.metadata().context("Failed to inspect opened file")?;
    let right = right.metadata().context("Failed to inspect opened file")?;
    Ok(left.is_file() && right.is_file() && left.len() == right.len())
}

#[cfg(unix)]
pub fn repository_file_identity(file: &File) -> Result<RepositoryEntryIdentity> {
    use std::os::unix::fs::MetadataExt;

    let metadata = file.metadata().context("Failed to inspect opened file")?;
    Ok(RepositoryEntryIdentity {
        platform: RepositoryEntryPlatformIdentity::Unix {
            device: metadata.dev(),
            inode: metadata.ino(),
        },
    })
}

#[cfg(not(unix))]
pub fn repository_file_identity(_file: &File) -> Result<RepositoryEntryIdentity> {
    bail!("stable repository file identity is unsupported on this platform")
}

#[cfg(unix)]
pub fn repository_path_identity(path: &Path) -> Result<RepositoryEntryIdentity> {
    use std::os::unix::fs::MetadataExt;

    let metadata = fs::symlink_metadata(path)
        .with_context(|| format!("Failed to identify {}", path.display()))?;
    Ok(RepositoryEntryIdentity {
        platform: RepositoryEntryPlatformIdentity::Unix {
            device: metadata.dev(),
            inode: metadata.ino(),
        },
    })
}

#[cfg(not(unix))]
pub fn repository_path_identity(_path: &Path) -> Result<RepositoryEntryIdentity> {
    bail!("stable repository path identity is unsupported on this platform")
}

#[cfg(unix)]
pub fn repository_permission_identity(permissions: &fs::Permissions) -> u32 {
    use std::os::unix::fs::PermissionsExt;

    permissions.mode()
}

pub fn repository_paths_same_filesystem(left: &Path, right: &Path) -> Result<bool> {
    let left = repository_path_identity(left)?;
    let right = repository_path_identity(right)?;
    Ok(match (&left.platform, &right.platform) {
        #[cfg(unix)]
        (
            RepositoryEntryPlatformIdentity::Unix { device: left, .. },
            RepositoryEntryPlatformIdentity::Unix { device: right, .. },
        ) => left == right,
        #[cfg(not(unix))]
        _ => false,
    })
}

#[cfg(not(unix))]
pub fn repository_permission_identity(permissions: &fs::Permissions) -> u32 {
    u32::from(permissions.readonly())
}
