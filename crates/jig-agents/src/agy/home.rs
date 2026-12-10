use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};

use cap_fs_ext::MetadataExt;
use cap_std::fs::Dir;

use anyhow::{Context, Result, bail};
use jig_tui::sanitize_text;

use super::Agy;
use crate::agent_provider::AgentProvider;
use crate::home_paths::{
    canonical_key, expand_tilde_path, home_name, is_bare_home_name, prefixed_home, same_path,
};

pub(super) const APP_DIR: &str = "antigravity-cli";
pub(super) const FILE_STORAGE: &str = "AGY_CLI_FORCE_FILE_TOKEN_STORAGE";
const PROFILES_DIR: &str = "agy-profiles";

#[derive(Clone)]
pub struct Home {
    /// Path spelling that selects this login mode when passed back to Jig.
    pub(super) path: PathBuf,
    /// Directory selected at discovery. File logins pass it directly to agy.
    pub(super) target: PathBuf,
    pub(super) native: bool,
    /// Set only when local conversation lookup selected this home for resume.
    pub(super) resolved_session: Option<String>,
    // Keep an open handle so a removed directory's identity cannot be recycled.
    // The first observation of a newly created native home is shared with the picker.
    directory: Arc<OnceLock<Directory>>,
}

struct Directory {
    _handle: Dir,
    identity: (u64, u64),
}

impl Directory {
    fn open(target: &Path) -> io::Result<Self> {
        let handle = Dir::open_ambient_dir(target, cap_std::ambient_authority())?;
        let meta = handle.dir_metadata()?;
        Ok(Self {
            _handle: handle,
            identity: (meta.dev(), meta.ino()),
        })
    }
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

    fn observe(path: &Path, native: bool) -> io::Result<Self> {
        let (target, dir) = open_home(path, native)?;
        // agy treats backslashes as separators even on Unix. The native
        // default uses HOME's spelling, while --gemini_dir uses the target.
        let route = if native { path } else { &target };
        if cfg!(unix) && route.as_os_str().as_encoded_bytes().contains(&b'\\') {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "Antigravity interprets backslashes in profile paths as directory separators",
            ));
        }
        Ok(Self {
            path: path.to_owned(),
            native,
            target,
            resolved_session: None,
            directory: Arc::new(dir.map(OnceLock::from).unwrap_or_default()),
        })
    }

    fn file_login_identity(&self) -> (u64, u64) {
        self.directory
            .get()
            .expect("file logins require an existing directory")
            .identity
    }

    pub(super) fn validate(&self) -> Result<Self> {
        self.check_directory(true)?;
        Ok(self.clone())
    }

    /// Conversation lookup relies on the identities (including absence)
    /// observed during discovery to establish coverage.
    pub(super) fn validate_lookup(&self) -> Result<()> {
        self.check_directory(false)
    }

    fn check_directory(&self, allow_first_creation: bool) -> Result<()> {
        let changed = || {
            format!(
                "Antigravity home changed since selection: {}",
                display(&self.path)
            )
        };
        let (target, current) = open_home(&self.path, self.native).with_context(changed)?;
        anyhow::ensure!(target == self.target, changed());
        let identity = current.as_ref().map(|dir| dir.identity);
        if allow_first_creation && let Some(dir) = current {
            self.directory.get_or_init(|| dir);
        }
        anyhow::ensure!(
            identity == self.directory.get().map(|dir| dir.identity),
            changed()
        );
        Ok(())
    }
}

fn open_home(path: &Path, native: bool) -> io::Result<(PathBuf, Option<Directory>)> {
    match path.canonicalize() {
        Ok(target) => {
            let dir = Directory::open(&target)?;
            Ok((target, Some(dir)))
        }
        Err(e) if native && e.kind() == ErrorKind::NotFound => match path.symlink_metadata() {
            Err(missing) if missing.kind() == ErrorKind::NotFound => {
                Ok((unlinked_target(path), None))
            }
            Ok(_) => Err(std::io::Error::new(
                ErrorKind::NotFound,
                "native home symlink target is missing",
            )),
            Err(error) => Err(error),
        },
        Err(error) => Err(error),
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

// Compare the profiles entry itself: its target can be HOME, and a volume
// can accept more than one spelling of its name.
fn is_profiles_dir(path: &Path, config: &Path) -> io::Result<bool> {
    let Some((parent, name)) = path.parent().zip(path.file_name()) else {
        return Ok(false);
    };
    if !same_path(parent, config) {
        return Ok(false);
    }
    if name == PROFILES_DIR {
        return Ok(true);
    }
    let dir = Dir::open_ambient_dir(config, cap_std::ambient_authority())?;
    let entry = dir.symlink_metadata(name)?;
    match dir.symlink_metadata(PROFILES_DIR) {
        Ok(profiles) => Ok((entry.dev(), entry.ino()) == (profiles.dev(), profiles.ino())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn existing_file_login(path: &Path) -> Result<Option<Home>> {
    match Home::observe(path, false) {
        Ok(home) => Ok(Some(home)),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(None)
        }
        Err(error) => Err(error).with_context(|| format!("Could not inspect {}", display(path))),
    }
}

pub(super) fn resolve(input: &Path) -> Result<Home> {
    let root = user_root()?;
    let default = root.join(".gemini");
    let config = root.join(".config");
    anyhow::ensure!(
        !input.as_os_str().is_empty(),
        "Antigravity home must not be empty"
    );
    let path = if native_alias(input) {
        default.clone()
    } else if is_bare_home_name(input) && input != Path::new("~") {
        let conventional = prefixed_home(&root, input.as_os_str(), "gemini-");
        let profile = config.join(PROFILES_DIR).join(input);
        return match (
            existing_file_login(&conventional)?,
            existing_file_login(&profile)?,
        ) {
            (Some(a), Some(b)) if a.file_login_identity() != b.file_login_identity() => bail!(
                "Ambiguous Antigravity home name '{}'; pass an explicit path",
                display(input)
            ),
            (Some(home), _) | (None, Some(home)) => Ok(home),
            _ => bail!(
                "Unknown Antigravity home '{}'; see `jig agy homes` or pass an existing path",
                display(input)
            ),
        };
    } else {
        expand_tilde_path(input, &root).unwrap_or_else(|| input.to_path_buf())
    };
    let path = std::path::absolute(path)?;
    // An entry reached through the profiles directory selects file login,
    // even when that directory itself is a symlink to HOME.
    let native = match path.parent() {
        _ if path == default => true,
        Some(parent) if path.file_name() == default.file_name() && same_path(parent, &root) => {
            !is_profiles_dir(parent, &config)?
        }
        _ => false,
    };
    let route = if native { &default } else { &path };
    Home::observe(route, native)
        .with_context(|| format!("Could not resolve Antigravity home {}", display(route)))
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
        entries: Vec::new(),
        warnings: Vec::new(),
        complete: true,
    };
    match Home::observe(&default, true) {
        Ok(home) => homes.entries.push(("default".into(), home)),
        Err(error) => homes.warn(&default, &error),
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
    // Deduplicate file logins independently of the native login.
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
        let home = match Home::observe(&path, false) {
            Ok(home) => home,
            Err(error) => {
                homes.warn(&path, &error);
                continue;
            }
        };
        if !seen.insert(home.file_login_identity()) {
            continue;
        }
        let filename = path.file_name().unwrap_or_default();
        let name = if path.parent() == Some(root) {
            home_name(&path)
        } else if filename == "~"
            || filename.as_encoded_bytes().starts_with(b"-")
            || native_alias(Path::new(filename))
        {
            path.to_string_lossy().into_owned()
        } else {
            filename.to_string_lossy().into_owned()
        };
        homes.entries.push((name, home));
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
    fn file_login_identity_follows_the_directory_across_distinct_canonical_paths() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("first");
        let second = root.path().join("second");
        fs::create_dir(&first).unwrap();
        let original = Home::observe(&first, false).unwrap();
        fs::rename(&first, &second).unwrap();
        let moved = Home::observe(&second, false).unwrap();
        assert_ne!(original.target, moved.target);
        assert_eq!(original.file_login_identity(), moved.file_login_identity());
        fs::create_dir(&first).unwrap();
        let replacement = Home::observe(&first, false).unwrap();
        assert_ne!(
            original.file_login_identity(),
            replacement.file_login_identity()
        );
    }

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
    fn revalidation_rejects_replaced_or_removed_directories_at_the_selected_path() {
        let root = tempfile::tempdir().unwrap();
        for name in [".gemini", ".gemini-work"] {
            fs::create_dir(root.path().join(name)).unwrap();
        }
        let homes = discover_in(root.path(), &|| false).unwrap();
        assert_eq!(homes.entries.len(), 2);
        for (_, home) in homes.entries {
            fs::write(home.path.join("ordinary-update"), b"fixture").unwrap();
            assert!(home.validate().is_ok());
            fs::rename(&home.path, home.path.with_extension("old")).unwrap();
            assert!(home.validate().is_err());
            fs::create_dir(&home.path).unwrap();
            let error = home.validate().err().unwrap();
            assert!(error.to_string().contains("changed since selection"));
        }
    }

    #[test]
    fn first_native_creation_is_pinned_across_clones() {
        let root = tempfile::tempdir().unwrap();
        let homes = discover_in(root.path(), &|| false).unwrap();
        let home = &homes.entries[0].1;
        let inspection = home.clone();
        assert!(inspection.validate().is_ok());
        fs::create_dir(&home.path).unwrap();
        assert!(inspection.validate().is_ok());
        fs::remove_dir(&home.path).unwrap();
        assert!(home.validate().is_err());
        fs::create_dir(&home.path).unwrap();
        assert!(home.validate().is_err());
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
