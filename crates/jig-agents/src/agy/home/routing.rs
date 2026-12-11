use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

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

// Keep a named route (including a profile symlink) when ascending back to it.
// A symlink to a different tree can also give `..` a parent outside this route.
fn parent_spelling(path: &Path) -> io::Result<PathBuf> {
    let parent = path.join("..");
    let dot = OsStr::new(".");
    for ancestor in path.ancestors().skip(1) {
        if same_entry(&parent, dot, ancestor, dot)? {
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

pub(super) fn selects_native(path: &Path, default: &Path, root: &Path) -> io::Result<bool> {
    let path = directory_spelling(path)?;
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
    let Some((dir, name)) = parent.parent().zip(parent.file_name()) else {
        return Ok(true);
    };
    Ok(!name.eq_ignore_ascii_case(PROFILES_DIR)
        || !same_entry(dir, name, &root.join(".config"), OsStr::new(PROFILES_DIR))?)
}
