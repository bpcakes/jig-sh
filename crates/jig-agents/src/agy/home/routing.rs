use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind};
use std::path::Path;

use cap_fs_ext::MetadataExt;

use super::{CONVENTIONAL_PREFIX, PROFILES_DIR};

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
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(e),
    }
}

fn same_entry(dir: &Path, name: &OsStr, other_dir: &Path, other_name: &OsStr) -> io::Result<bool> {
    let Some(id) = entry_id(dir, name)? else {
        return Ok(false);
    };
    Ok(Some(id) == entry_id(other_dir, other_name)?)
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

pub(super) fn selects_native(path: &Path, default: &Path, root: &Path) -> io::Result<bool> {
    if path == default {
        return Ok(true);
    }
    let Some((parent, name)) = path.parent().zip(path.file_name()) else {
        return Ok(false);
    };
    if !name.eq_ignore_ascii_case(".gemini") {
        return Ok(false);
    }
    let dot = OsStr::new(".");
    if parent != root && !same_entry(parent, dot, root, dot)? {
        return Ok(false);
    }
    if name != ".gemini" && !same_entry(root, OsStr::new(".gemini"), parent, name)? {
        return Ok(false);
    }

    // The same native entry can be reached through the profiles directory.
    // For a trailing `..`, find the last named directory on the route that
    // actually denotes this parent. Lexically removing components can cross a symlink.
    for route in parent.ancestors() {
        let Some((dir, name)) = route.parent().zip(route.file_name()) else {
            continue;
        };
        if route != parent && !same_entry(route, dot, parent, dot)? {
            continue;
        }
        return Ok(!name.eq_ignore_ascii_case(PROFILES_DIR)
            || !same_entry(dir, name, &root.join(".config"), OsStr::new(PROFILES_DIR))?);
    }
    Ok(true)
}
