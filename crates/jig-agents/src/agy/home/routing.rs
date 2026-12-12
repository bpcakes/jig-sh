use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Component, Path, PathBuf};

use cap_fs_ext::MetadataExt;

use super::{CONVENTIONAL_PREFIX, PROFILES_DIR, Route, missing};

// Inspect the entry in its parent, preserving the identity of a final symlink.
fn entry_id(parent: &Path, name: &OsStr) -> io::Result<Option<(u64, u64)>> {
    // On Unix a searchable parent need not be readable to inspect an entry.
    #[cfg(unix)]
    let metadata = std::fs::symlink_metadata(parent.join(name));
    #[cfg(not(unix))]
    let metadata = cap_std::fs::Dir::open_ambient_dir(parent, cap_std::ambient_authority())
        .and_then(|dir| dir.symlink_metadata(name));
    match metadata {
        Ok(metadata) => Ok(Some((metadata.dev(), metadata.ino()))),
        Err(e) if missing(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

// Bind mounts can expose different children under one device and inode.
// Check the mount both for parent aliases and for case variants of the entry.
fn same_entry(dir: &Path, name: &OsStr, other_dir: &Path, other_name: &OsStr) -> io::Result<bool> {
    let Some(id) = entry_id(dir, name)? else {
        return Ok(false);
    };
    if Some(id) != entry_id(other_dir, other_name)? {
        return Ok(false);
    }
    #[cfg(target_os = "linux")]
    {
        let left = dir.join(name);
        let right = other_dir.join(other_name);
        if let (Some(a), Some(b)) = (mount_id(&left)?, mount_id(&right)?) {
            return Ok(a == b);
        }
        // A kernel without mount IDs can still confirm ordinary symlinks.
        // Different spellings alone cannot distinguish case aliases from binds.
        if left.canonicalize()? != right.canonicalize()? {
            return Err(io::Error::other(
                "Could not distinguish Antigravity profile mounts. Use default or an unambiguous profile path.",
            ));
        }
    }
    Ok(true)
}

#[cfg(target_os = "linux")]
fn mount_id(path: &Path) -> io::Result<Option<u64>> {
    use rustix::fs::{AtFlags, CWD, StatxFlags, statx};
    match statx(CWD, path, AtFlags::SYMLINK_NOFOLLOW, StatxFlags::MNT_ID) {
        Ok(stat) => Ok((stat.stx_mask & StatxFlags::MNT_ID.bits() != 0).then_some(stat.stx_mnt_id)),
        Err(rustix::io::Errno::NOSYS) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn same_directory_route(left: &Path, right: &Path) -> io::Result<bool> {
    let dot = OsStr::new(".");
    same_entry(left, dot, right, dot)
}

pub(super) fn is_conventional(parent: &Path, name: &OsStr) -> io::Result<bool> {
    let Some(stem) = name.as_encoded_bytes().strip_prefix(b".") else {
        return Ok(false);
    };
    let Some((prefix, suffix)) = stem.split_at_checked(CONVENTIONAL_PREFIX.len()) else {
        return Ok(false);
    };
    if prefix == CONVENTIONAL_PREFIX.as_bytes() {
        return Ok(true);
    }
    if !prefix.eq_ignore_ascii_case(CONVENTIONAL_PREFIX.as_bytes()) {
        return Ok(false);
    }
    // Test the spelling used by bare-name resolution, preserving the suffix.
    let mut conventional = OsString::from(".");
    conventional.push(CONVENTIONAL_PREFIX);
    // SAFETY: suffix comes from this OsStr immediately after the ASCII '-' boundary.
    conventional.push(unsafe { OsStr::from_encoded_bytes_unchecked(suffix) });
    same_entry(parent, name, parent, &conventional)
}

// A selector names an entry. When it comes from the shell, keep that
// spelling only if it still leads to the actual working directory.
fn logical_cwd(cwd: &Path) -> Option<PathBuf> {
    let pwd = PathBuf::from(std::env::var_os("PWD")?);
    (pwd != cwd
        && pwd.is_absolute()
        && !pwd.components().any(|c| c == Component::ParentDir)
        && pwd.canonicalize().is_ok_and(|target| target == cwd))
    .then_some(pwd)
}

/// Preserve the requested login separately from the directory it points at.
/// Only an unnamed ancestor of the physical cwd lacks a route of its own.
pub(super) fn resolve_path(input: &Path, root: &Path) -> io::Result<Route> {
    let default = root.join(".gemini");
    let (path, physical_cwd) = if input.is_absolute() || !cfg!(unix) {
        (std::path::absolute(input)?, None)
    } else {
        let cwd = std::env::current_dir()?;
        match logical_cwd(&cwd) {
            Some(pwd) => (std::path::absolute(pwd.join(input))?, None),
            None => (std::path::absolute(cwd.join(input))?, Some(cwd)),
        }
    };
    let spelling = directory_spelling(&path)?;
    if is_native_entry(&spelling, &default, root)? {
        return Ok(Route::Native(default));
    }

    // Without a logical route, the same cwd may belong to either login.
    // A real profile entry takes precedence over an alias from ~/.gemini.
    if let Some(cwd) = physical_cwd
        && input.file_name().is_none()
        && cwd.starts_with(&spelling)
        && default
            .canonicalize()
            .is_ok_and(|native| native == *spelling)
        && !is_physical_profile(&spelling, root)?
    {
        return Ok(Route::Native(default));
    }
    Ok(Route::File(path))
}

// Compare the directories *containing* the profile. A profiles directory
// may itself be a symlink, including one whose target has another name.
fn is_physical_profile(path: &Path, root: &Path) -> io::Result<bool> {
    let Some((parent, name)) = path.parent().zip(path.file_name()) else {
        return Ok(false);
    };
    Ok(
        (is_conventional(parent, name)? && same_directory_route(parent, root)?)
            || same_directory_route(parent, &root.join(".config").join(PROFILES_DIR))?,
    )
}

// Keep a named route (including a profile symlink) when ascending back to it.
// A symlink to a different tree can also give `..` a parent outside this route.
fn parent_spelling(path: &Path) -> io::Result<PathBuf> {
    let parent = path.join("..");
    for ancestor in path.ancestors().skip(1) {
        if same_directory_route(&parent, ancestor)? {
            return Ok(ancestor.to_owned());
        }
    }
    parent.canonicalize()
}

fn directory_spelling(path: &Path) -> io::Result<Cow<'_, Path>> {
    if !path.components().any(|c| c == Component::ParentDir) {
        return Ok(Cow::Borrowed(path));
    }
    let mut route = PathBuf::new();
    for component in path.components() {
        if component == Component::ParentDir {
            route = parent_spelling(&route)?;
        } else {
            route.push(component);
        }
    }
    Ok(Cow::Owned(route))
}

fn is_native_entry(path: &Path, default: &Path, root: &Path) -> io::Result<bool> {
    if path == default {
        return Ok(true);
    }
    let Some((parent, name)) = path.parent().zip(path.file_name()) else {
        return Ok(false);
    };
    if !name.eq_ignore_ascii_case(".gemini") {
        return Ok(false);
    }
    if parent != root && !same_directory_route(parent, root)? {
        return Ok(false);
    }
    if name != ".gemini" && !same_entry(root, OsStr::new(".gemini"), parent, name)? {
        return Ok(false);
    }

    // The same .gemini entry can be reached through a profiles symlink
    // pointing at HOME. Here it is the spelling of that link that matters.
    let Some((dir, name)) = parent.parent().zip(parent.file_name()) else {
        return Ok(true);
    };
    Ok(!name.eq_ignore_ascii_case(PROFILES_DIR)
        || !same_entry(dir, name, &root.join(".config"), OsStr::new(PROFILES_DIR))?)
}
