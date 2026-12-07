use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use jig_tui::sanitize_text;

use super::Agy;
use crate::agent_provider::AgentProvider;
use crate::home_paths::{
    canonical_key, expand_tilde_path, home_name, is_bare_home_name, prefixed_home, same_path,
};

pub(super) const APP_DIR: &str = "antigravity-cli";
pub(super) const FILE_STORAGE: &str = "AGY_CLI_FORCE_FILE_TOKEN_STORAGE";

#[derive(Clone)]
pub struct Home {
    /// Path spelling that selects this login mode when passed back to Jig.
    pub(super) path: PathBuf,
    /// Directory selected at discovery. File logins pass it directly to agy.
    pub(super) target: PathBuf,
    pub(super) native: bool,
}

impl Home {
    pub(super) fn command(&self) -> Command {
        let mut command = Command::new(Agy::METADATA.executable());
        // These environment controls route inconsistently across agy subcommands.
        command
            .env_remove("ANTIGRAVITY_GEMINI_DIR")
            .env_remove("ANTIGRAVITY_APP_DATA_DIR");
        if !self.native {
            let mut root = OsString::from("--gemini_dir=");
            root.push(&self.target);
            command
                .arg(root)
                .arg(format!("--app_data_dir={APP_DIR}"))
                .env(FILE_STORAGE, "1");
        }
        command
    }

    pub(super) fn validate(&self) -> Result<Self> {
        let current = match self.path.canonicalize() {
            Ok(current) => current,
            Err(error)
                if self.native
                    && error.kind() == ErrorKind::NotFound
                    && self
                        .path
                        .symlink_metadata()
                        .is_err_and(|e| e.kind() == ErrorKind::NotFound) =>
            {
                // agy can create a previously absent native directory on first launch.
                unlinked_target(&self.path)
            }
            Err(error) => {
                return Err(error).with_context(|| {
                    format!("Could not resolve Antigravity home {}", display(&self.path))
                });
            }
        };
        anyhow::ensure!(
            current == self.target,
            "Antigravity home changed since selection: {}",
            display(&self.path)
        );
        anyhow::ensure!(
            current.is_dir() || (self.native && !current.try_exists()?),
            "Antigravity home is not a directory: {}",
            display(&self.path)
        );
        Ok(self.clone())
    }
}

fn unlinked_target(path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => canonical_key(parent).join(name),
        _ => path.to_owned(),
    }
}

pub(super) fn display(path: &Path) -> String {
    sanitize_text(&path.to_string_lossy())
}

fn user_root() -> Result<PathBuf> {
    dirs::home_dir().context("Could not determine the user home directory")
}

fn native_alias(input: &Path) -> bool {
    input == Path::new("default") || input == Path::new("agy")
}

fn existing_directory(path: &Path) -> Result<bool> {
    match fs::metadata(path) {
        Ok(meta) => Ok(meta.is_dir()),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(false)
        }
        Err(error) => Err(error).with_context(|| format!("Could not inspect {}", display(path))),
    }
}

pub(super) fn resolve(input: &Path) -> Result<Home> {
    let root = user_root()?;
    let default = root.join(".gemini");
    anyhow::ensure!(
        !input.as_os_str().is_empty(),
        "Antigravity home must not be empty"
    );
    let path = if native_alias(input) {
        default.clone()
    } else if is_bare_home_name(input) && input != Path::new("~") {
        let conventional = prefixed_home(&root, input.as_os_str(), "gemini-");
        let profile = root.join(".config/agy-profiles").join(input);
        match (
            existing_directory(&conventional)?,
            existing_directory(&profile)?,
        ) {
            (true, true) if canonical_key(&conventional) != canonical_key(&profile) => bail!(
                "Ambiguous Antigravity home name '{}'; pass an explicit path",
                display(input)
            ),
            (true, _) => conventional,
            (_, true) => profile,
            _ => bail!(
                "Unknown Antigravity home '{}'; see `jig agy homes` or pass an existing path",
                display(input)
            ),
        }
    } else {
        expand_tilde_path(input, &root).unwrap_or_else(|| input.to_path_buf())
    };
    // Resolve the parent only when identifying the native spelling. Following
    // the final symlink here would turn a named file login into a keyring login.
    let path = std::path::absolute(path)?;
    let native = path.file_name() == default.file_name()
        && path.parent().is_some_and(|parent| same_path(parent, &root));
    Home {
        native,
        target: path
            .canonicalize()
            .unwrap_or_else(|_| unlinked_target(&path)),
        path,
    }
    .validate()
}

pub(super) struct Homes {
    pub entries: Vec<(String, Home)>,
    pub warnings: Vec<String>,
    pub complete: bool,
}

pub(super) fn discover(cancelled: &(dyn Fn() -> bool + Sync)) -> Result<Homes> {
    discover_in(&user_root()?, cancelled)
}

fn discover_in(root: &Path, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<Homes> {
    let check = || -> Result<()> {
        anyhow::ensure!(!cancelled(), "Antigravity home discovery was cancelled");
        Ok(())
    };
    check()?;
    let default = root.join(".gemini");
    let mut homes = Homes {
        entries: vec![(
            "default".into(),
            Home {
                path: default.clone(),
                target: default
                    .canonicalize()
                    .unwrap_or_else(|_| unlinked_target(&default)),
                native: true,
            },
        )],
        warnings: Vec::new(),
        complete: true,
    };
    check()?;
    match fs::metadata(&default) {
        Ok(meta) if !meta.is_dir() => homes.warnings.push(format!(
            "Antigravity home is not a directory: {}",
            display(&default)
        )),
        Err(error) if error.kind() != ErrorKind::NotFound => homes.warn(&default, &error),
        _ => {}
    }
    let mut paths = Vec::new();
    for (parent, conventional) in [(root, true), (&root.join(".config/agy-profiles"), false)] {
        check()?;
        match fs::read_dir(parent) {
            Ok(entries) => {
                for entry in entries {
                    check()?;
                    match entry {
                        Ok(e)
                            if !conventional
                                || e.file_name().as_encoded_bytes().starts_with(b".gemini-") =>
                        {
                            paths.push(e.path())
                        }
                        Ok(_) => {}
                        Err(e) => homes.warn(parent, &e),
                    }
                }
            }
            Err(e) if !conventional && e.kind() == ErrorKind::NotFound => {}
            Err(e) => homes.warn(parent, &e),
        }
    }
    check()?;
    paths.sort();
    // The native login is already present. Only alternate file logins share
    // this set, even when the native and an alternate directory coincide.
    let mut seen = HashSet::new();
    for path in paths {
        check()?;
        match fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => continue,
            Err(error) => {
                homes.warn(&path, &error);
                continue;
            }
        }
        check()?;
        let key = match path.canonicalize() {
            Ok(key) => key,
            Err(error) => {
                homes.warn(&path, &error);
                continue;
            }
        };
        if !seen.insert(key.clone()) {
            continue;
        }
        let filename = path.file_name().unwrap_or_default();
        let name = if path.parent() == Some(root) {
            home_name(&path)
        } else if native_alias(Path::new(filename)) {
            path.to_string_lossy().into_owned()
        } else {
            filename.to_string_lossy().into_owned()
        };
        homes.entries.push((
            name,
            Home {
                path,
                target: key,
                native: false,
            },
        ));
    }
    check()?;
    Ok(homes)
}

impl Homes {
    fn warn(&mut self, path: &Path, error: &std::io::Error) {
        self.complete &= matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory);
        self.warnings
            .push(format!("Could not inspect {}: {error}", display(path)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn cancellation_interrupts_an_in_progress_directory_scan() {
        let root = tempfile::tempdir().unwrap();
        for n in 0..20 {
            // These are not candidates. Only polling during enumeration can
            // observe cancellation before this scan completes.
            fs::create_dir(root.path().join(format!("example-{n}"))).unwrap();
        }
        let polls = AtomicUsize::new(0);
        let cancelled = || polls.fetch_add(1, Ordering::Relaxed) == 10;
        let error = discover_in(root.path(), &cancelled).err().unwrap();
        assert!(error.to_string().contains("cancelled"));
        assert_eq!(polls.into_inner(), 11);
    }

    #[test]
    #[cfg(unix)]
    fn revalidation_checks_the_live_native_symlink_target() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let default = root.path().join(".gemini");
        let first = root.path().join("first");
        let second = root.path().join("second");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        symlink(&first, &default).unwrap();
        let homes = discover_in(root.path(), &|| false).unwrap();
        let native = &homes.entries[0].1;
        assert!(Agy.revalidate(native).is_ok());
        let replacement = root.path().join("replacement");
        symlink(&second, &replacement).unwrap();
        fs::rename(replacement, &default).unwrap();
        let error = Agy.revalidate(native).err().unwrap();
        assert!(error.to_string().contains("changed since selection"));
        assert!(first.is_dir());
    }

    #[test]
    fn pre_cancelled_quota_and_resume_stop_before_inspection() {
        use crate::agent_provider::SessionProvider;
        let mut no_progress = |_, _| panic!("inspection started after cancellation");
        let usage = Agy.homes_report(true, &|| true, &mut no_progress);
        let lookup = Agy.resolve_session(
            "12345678-1234-4321-8765-123456789abc",
            &|| true,
            &mut no_progress,
        );
        assert!(
            usage
                .unwrap_err()
                .to_string()
                .contains("discovery was cancelled")
        );
        assert!(
            lookup
                .err()
                .unwrap()
                .to_string()
                .contains("discovery was cancelled")
        );
    }
}
