use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result};
use cap_fs_ext::MetadataExt;
use cap_std::fs::Dir;
use jig_tui::sanitize_text;

use super::{Agy, native_command};
use crate::agent_provider::AgentProvider;
use crate::home_paths::{canonical_key, expand_tilde_path, is_bare_home_name, prefixed_home};

mod discovery;
mod routing;

pub(super) use discovery::discover;

pub(super) const APP_DIR: &str = "antigravity-cli";
pub(super) const FILE_STORAGE: &str = "AGY_CLI_FORCE_FILE_TOKEN_STORAGE";
const PROFILES_DIR: &str = "agy-profiles";
const CONVENTIONAL_PREFIX: &str = "gemini-";

/// The exact selector and login chosen before opening the directory.
#[derive(Clone)]
enum Route {
    Native(PathBuf),
    File(PathBuf),
}

impl Route {
    fn path(&self) -> &Path {
        match self {
            Self::Native(path) | Self::File(path) => path,
        }
    }
}

/// A native login remains distinct from every file login, even at the same root.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum LoginId {
    Native,
    File(u64, u64),
}

#[derive(Clone)]
pub struct Home {
    route: Route,
    /// Directory selected at discovery. File logins pass it directly to agy.
    pub(super) target: PathBuf,
    /// Set only when local conversation lookup selected this home for resume.
    pub(super) resolved_session: Option<Arc<super::resume::ResolvedSession>>,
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
    pub(super) fn path(&self) -> &Path {
        self.route.path()
    }

    pub(super) fn is_native(&self) -> bool {
        matches!(self.route, Route::Native(_))
    }

    pub(super) fn command(&self) -> Command {
        let mut command = native_command(&Agy::METADATA.executable());
        if !self.is_native() {
            let mut root = OsString::from("--gemini_dir=");
            root.push(&self.target);
            command
                .arg(root)
                .arg(format!("--app_data_dir={APP_DIR}"))
                .env(FILE_STORAGE, "1");
        }
        command
    }

    fn observe(route: Route) -> io::Result<Self> {
        let (target, dir) = open_home(&route)?;
        // agy treats backslashes as separators even on Unix. The native
        // default uses HOME's spelling, while --gemini_dir uses the target.
        let argument = match &route {
            Route::Native(path) => path,
            Route::File(_) => &target,
        };
        if cfg!(unix) && argument.as_os_str().as_encoded_bytes().contains(&b'\\') {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "Antigravity interprets backslashes in profile paths as directory separators",
            ));
        }
        Ok(Self {
            route,
            target,
            resolved_session: None,
            directory: Arc::new(dir.map(OnceLock::from).unwrap_or_default()),
        })
    }

    pub(super) fn login_id(&self) -> LoginId {
        match self.route {
            Route::Native(_) => LoginId::Native,
            Route::File(_) => {
                let (dev, ino) = self
                    .directory
                    .get()
                    .expect("file logins require an existing directory")
                    .identity;
                LoginId::File(dev, ino)
            }
        }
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
                display(self.path())
            )
        };
        let (target, current) = open_home(&self.route).with_context(changed)?;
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

fn open_home(route: &Route) -> io::Result<(PathBuf, Option<Directory>)> {
    let path = route.path();
    match path.canonicalize() {
        Ok(target) => {
            let dir = Directory::open(&target)?;
            Ok((target, Some(dir)))
        }
        Err(e) if matches!(route, Route::Native(_)) && e.kind() == ErrorKind::NotFound => {
            match path.symlink_metadata() {
                Err(missing) if missing.kind() == ErrorKind::NotFound => {
                    Ok((unlinked_target(path), None))
                }
                Ok(_) => Err(std::io::Error::new(
                    ErrorKind::NotFound,
                    "native home symlink target is missing",
                )),
                Err(error) => Err(error),
            }
        }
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

pub(super) fn missing(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

fn user_root() -> Result<PathBuf> {
    dirs::home_dir().context("Could not determine the user home directory")
}

fn native_alias(input: &Path) -> bool {
    input == Path::new("default") || input == Path::new("agy")
}

fn existing_file_login(path: &Path) -> Result<Option<Home>> {
    match Home::observe(Route::File(path.to_owned())) {
        Ok(home) => Ok(Some(home)),
        Err(error) if missing(&error) => Ok(None),
        Err(error) => Err(error).with_context(|| format!("Could not inspect {}", display(path))),
    }
}

fn resolve_name(root: &Path, input: &Path) -> Result<Home> {
    let name = input.as_os_str();
    let mut paths = vec![
        prefixed_home(root, name, CONVENTIONAL_PREFIX),
        root.join(".config").join(PROFILES_DIR).join(input),
    ];
    // A listed name like `gemini-work` is also a valid NAME in `.gemini-NAME`.
    if name
        .as_encoded_bytes()
        .starts_with(CONVENTIONAL_PREFIX.as_bytes())
    {
        let mut literal = OsString::from(format!(".{CONVENTIONAL_PREFIX}"));
        literal.push(name);
        paths.push(root.join(literal));
    }
    let mut selected: Option<Home> = None;
    for path in paths {
        let Some(home) = existing_file_login(&path)? else {
            continue;
        };
        if let Some(previous) = &selected {
            anyhow::ensure!(
                previous.login_id() == home.login_id(),
                "Ambiguous Antigravity home name '{}'; pass an explicit path",
                display(input)
            );
        } else {
            selected = Some(home);
        }
    }
    selected.with_context(|| {
        format!(
            "Unknown Antigravity home '{}'; see `jig agy homes` or pass an existing path",
            display(input)
        )
    })
}

pub(super) fn resolve(input: &Path) -> Result<Home> {
    let root = user_root()?;
    anyhow::ensure!(
        !input.as_os_str().is_empty(),
        "Antigravity home must not be empty"
    );
    let route = if native_alias(input) {
        Route::Native(root.join(".gemini"))
    } else if is_bare_home_name(input) && input != Path::new("~") {
        return resolve_name(&root, input);
    } else {
        let expanded = expand_tilde_path(input, &root);
        routing::resolve_path(expanded.as_deref().unwrap_or(input), &root)
            .with_context(|| format!("Could not resolve Antigravity home {}", display(input)))?
    };
    Home::observe(route)
        .with_context(|| format!("Could not resolve Antigravity home {}", display(input)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use discovery::discover_in;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn file_login_identity_follows_the_directory_across_distinct_canonical_paths() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("first");
        let second = root.path().join("second");
        fs::create_dir(&first).unwrap();
        let original = Home::observe(Route::File(first.clone())).unwrap();
        fs::rename(&first, &second).unwrap();
        let moved = Home::observe(Route::File(second)).unwrap();
        assert_ne!(original.target, moved.target);
        assert_eq!(original.login_id(), moved.login_id());
        fs::create_dir(&first).unwrap();
        let replacement = Home::observe(Route::File(first)).unwrap();
        assert_ne!(original.login_id(), replacement.login_id());
    }

    #[test]
    #[cfg(unix)]
    fn multiple_routes_to_one_file_login_share_one_pinned_directory() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join(".gemini-a");
        let alias = root.path().join(".gemini-b");
        fs::create_dir(&first).unwrap();
        symlink(&first, &alias).unwrap();
        let homes = discover_in(root.path(), &|| false).unwrap();
        assert_eq!(homes.logins.len(), 2);
        let routes = homes.into_routes();
        let file_routes = routes
            .iter()
            .filter(|home| !home.is_native())
            .collect::<Vec<_>>();
        let [a, b] = file_routes.as_slice() else {
            panic!("both file routes must be searchable")
        };
        assert_eq!([a.path(), b.path()], [first.as_path(), alias.as_path()]);
        assert!(Arc::ptr_eq(&a.directory, &b.directory));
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
        let native = &homes.logins[0].1;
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
        assert_eq!(homes.logins.len(), 2);
        for (_, home) in homes.logins {
            fs::write(home.path().join("ordinary-update"), b"fixture").unwrap();
            assert!(home.validate().is_ok());
            fs::rename(home.path(), home.path().with_extension("old")).unwrap();
            assert!(home.validate().is_err());
            fs::create_dir(home.path()).unwrap();
            let error = home.validate().err().unwrap();
            assert!(error.to_string().contains("changed since selection"));
        }
    }

    #[test]
    fn first_native_creation_is_pinned_across_clones() {
        let root = tempfile::tempdir().unwrap();
        let homes = discover_in(root.path(), &|| false).unwrap();
        let home = &homes.logins[0].1;
        let inspection = home.clone();
        assert!(inspection.validate().is_ok());
        fs::create_dir(home.path()).unwrap();
        assert!(inspection.validate().is_ok());
        fs::remove_dir(home.path()).unwrap();
        assert!(home.validate().is_err());
        fs::create_dir(home.path()).unwrap();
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
