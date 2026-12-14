use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;

use super::{
    CONVENTIONAL_PREFIX, Home, PROFILES_DIR, Route, display, missing, native_alias, routing,
    user_root,
};
use crate::home_paths::home_name;

#[derive(Default)]
pub(in crate::agy) struct Homes {
    /// One representative per login, in discovery order.
    pub logins: Vec<(String, Home)>,
    aliases: Vec<Home>,
    unavailable: Vec<Unavailable>,
}

struct Unavailable {
    path: PathBuf,
    // Non-directories and the absent optional profiles directory are
    // negative observations for lookup, even though neither warrants a warning.
    warning: Option<io::Error>,
}

impl Homes {
    fn record_absence(&mut self, path: PathBuf) {
        self.unavailable.push(Unavailable {
            path,
            warning: None,
        });
    }

    fn warn(&mut self, path: &Path, error: io::Error) {
        self.unavailable.push(Unavailable {
            path: path.to_owned(),
            warning: Some(error),
        });
    }

    pub fn warning_messages(&self) -> Vec<String> {
        self.unavailable
            .iter()
            .filter_map(|entry| {
                let error = entry.warning.as_ref()?;
                Some(format!(
                    "Could not inspect {}: {error}",
                    display(&entry.path)
                ))
            })
            .collect()
    }

    pub fn representation_lossy(&self) -> bool {
        self.logins
            .iter()
            .any(|(_, home)| home.path().to_str().is_none())
            || self
                .unavailable
                .iter()
                .any(|entry| entry.warning.is_some() && entry.path.to_str().is_none())
    }

    /// Only known absences can support a complete lookup. Keep the paths so
    /// both verification passes can confirm that they still lead nowhere.
    pub fn lookup_absences(&self) -> Option<Vec<PathBuf>> {
        self.unavailable
            .iter()
            .map(|entry| {
                entry
                    .warning
                    .as_ref()
                    .is_none_or(missing)
                    .then(|| entry.path.clone())
            })
            .collect()
    }

    /// Bind mounts can expose different children under two routes to one
    /// login. Conversation lookup needs the aliases as well as the listed paths.
    pub fn into_routes(self) -> Vec<Home> {
        self.logins
            .into_iter()
            .map(|(_, home)| home)
            .chain(self.aliases)
            .collect()
    }
}

pub(in crate::agy) fn discover(cancelled: &(dyn Fn() -> bool + Sync)) -> Result<Homes> {
    discover_in(&user_root()?, cancelled)
}

pub(super) fn discover_in(root: &Path, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<Homes> {
    let check = || -> Result<()> {
        anyhow::ensure!(!cancelled(), "Antigravity home discovery was cancelled");
        Ok(())
    };
    check()?;
    let default = root.join(".gemini");
    let mut homes = Homes::default();
    match Home::observe(Route::Native(default.clone())) {
        Ok(home) => homes.logins.push(("default".into(), home)),
        Err(error) => homes.warn(&default, error),
    }
    let mut paths = Vec::new();
    for (parent, conventional) in [
        (root, true),
        (&root.join(".config").join(PROFILES_DIR), false),
    ] {
        check()?;
        match fs::read_dir(parent) {
            Ok(entries) => {
                for entry in entries {
                    check()?;
                    match entry.and_then(|e| {
                        let keep =
                            !conventional || routing::is_conventional(parent, &e.file_name())?;
                        Ok(keep.then(|| e.path()))
                    }) {
                        Ok(Some(path)) => paths.push(path),
                        Ok(None) => {}
                        Err(e) => homes.warn(parent, e),
                    }
                }
            }
            Err(e) if !conventional && e.kind() == ErrorKind::NotFound => {
                homes.record_absence(parent.to_owned());
            }
            Err(e) => homes.warn(parent, e),
        }
    }
    check()?;
    paths.sort();
    let mut directories = HashMap::new();
    for path in paths {
        check()?;
        match fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                homes.record_absence(path);
                continue;
            }
            Err(error) => {
                homes.warn(&path, error);
                continue;
            }
        }
        check()?;
        let mut home = match Home::observe(Route::File(path.clone())) {
            Ok(home) => home,
            Err(error) => {
                homes.warn(&path, error);
                continue;
            }
        };
        // A login needs only one pinned directory handle, even when it has
        // many paths. Each path still retains its own target for resume.
        match directories.entry(home.login_id()) {
            Entry::Occupied(entry) => {
                home.directory = Arc::clone(entry.get());
                homes.aliases.push(home);
                continue;
            }
            Entry::Vacant(entry) => {
                entry.insert(Arc::clone(&home.directory));
            }
        }
        let filename = path.file_name().unwrap_or_default();
        let name = if path.parent() == Some(root) {
            // Bare-name resolution recognizes the lowercase prefix.
            let mut name = home_name(&path);
            name[..CONVENTIONAL_PREFIX.len()].make_ascii_lowercase();
            name
        } else if filename == "~"
            || filename.as_encoded_bytes().starts_with(b"-")
            || native_alias(Path::new(filename))
        {
            path.to_string_lossy().into_owned()
        } else {
            filename.to_string_lossy().into_owned()
        };
        homes.logins.push((name, home));
    }
    check()?;
    Ok(homes)
}
