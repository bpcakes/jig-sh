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
    canonical_key, expand_tilde_path, home_name, is_bare_home_name, prefixed_home,
};

pub(super) const APP_DIR: &str = "antigravity-cli";
pub(super) const FILE_STORAGE: &str = "AGY_CLI_FORCE_FILE_TOKEN_STORAGE";

#[derive(Clone)]
pub struct Home {
    pub(super) path: PathBuf,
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
            root.push(&self.path);
            command
                .arg(root)
                .arg(format!("--app_data_dir={APP_DIR}"))
                .env(FILE_STORAGE, "1");
        }
        command
    }

    pub(super) fn validate(&self) -> Result<Self> {
        if self.native && !self.path.try_exists()? {
            return Ok(self.clone());
        }
        anyhow::ensure!(
            self.path.is_dir(),
            "Antigravity home is not a directory: {}",
            display(&self.path)
        );
        Ok(self.clone())
    }
}

pub(super) fn display(path: &Path) -> String {
    sanitize_text(&path.to_string_lossy())
}

fn user_root() -> Result<PathBuf> {
    dirs::home_dir().context("Could not determine the user home directory")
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
    let path = if input == Path::new("default") || input == Path::new("agy") {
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
    let path = canonical_key(&std::path::absolute(path)?);
    Home {
        native: path == canonical_key(&default),
        path,
    }
    .validate()
}

pub(super) struct Homes {
    pub entries: Vec<(String, Home)>,
    pub warnings: Vec<String>,
    pub complete: bool,
}

pub(super) fn discover() -> Result<Homes> {
    let root = user_root()?;
    let default = canonical_key(&root.join(".gemini"));
    let mut homes = Homes {
        entries: vec![(
            "default".into(),
            Home {
                path: default.clone(),
                native: true,
            },
        )],
        warnings: Vec::new(),
        complete: true,
    };
    match fs::metadata(&default) {
        Ok(meta) if !meta.is_dir() => homes.warnings.push(format!(
            "Antigravity home is not a directory: {}",
            display(&default)
        )),
        Err(error) if error.kind() != ErrorKind::NotFound => homes.warn(&default, &error),
        _ => {}
    }
    let mut paths = Vec::new();
    for (parent, conventional) in [(&root, true), (&root.join(".config/agy-profiles"), false)] {
        match fs::read_dir(parent) {
            Ok(entries) => {
                for entry in entries {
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
    paths.sort();
    let mut seen = HashSet::from([default]);
    for path in paths {
        match fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => match path.canonicalize() {
                Ok(key) if seen.insert(key.clone()) => {
                    let name = if path.parent() == Some(&root) {
                        home_name(&path)
                    } else {
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    };
                    homes.entries.push((
                        name,
                        Home {
                            path: key,
                            native: false,
                        },
                    ));
                }
                Ok(_) => {}
                Err(e) => homes.warn(&path, &e),
            },
            Ok(_) => {}
            Err(e) => homes.warn(&path, &e),
        }
    }
    Ok(homes)
}

impl Homes {
    fn warn(&mut self, path: &Path, error: &std::io::Error) {
        self.complete &= matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory);
        self.warnings
            .push(format!("Could not inspect {}: {error}", display(path)));
    }
}
