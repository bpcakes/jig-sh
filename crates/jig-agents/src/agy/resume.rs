use std::fs;
use std::io::ErrorKind;

use anyhow::{Result, bail};

use super::home::{APP_DIR, Home, discover, display};

pub fn normalize_session_id(session: &str) -> Result<String> {
    crate::session_id::normalize(session, "Antigravity")
}

pub(super) fn lookup(
    session: &str,
    cancelled: &(dyn Fn() -> bool + Sync),
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Home> {
    let id = normalize_session_id(session)?;
    let homes = discover(cancelled)?;
    let total = homes.entries.len();
    let mut complete = homes.complete;
    let mut warnings = homes.warnings;
    let mut matches = Vec::new();
    progress(0, total);
    for (i, (_, home)) in homes.entries.iter().enumerate() {
        anyhow::ensure!(!cancelled(), "Antigravity session lookup was cancelled");
        match contains_conversation(home, &id) {
            Ok(true) => matches.push(home),
            Ok(false) => {}
            Err(error) => {
                complete = false;
                warnings.push(error);
            }
        }
        progress(i + 1, total);
    }
    // Both a unique match and a definitive miss depend on the negative
    // probes. Recheck their routes after the last home has been searched.
    if complete && matches.len() <= 1 {
        for (_, home) in &homes.entries {
            anyhow::ensure!(!cancelled(), "Antigravity session lookup was cancelled");
            if let Err(error) = home.validate_lookup() {
                complete = false;
                warnings.push(error.to_string());
                break;
            }
        }
    }
    anyhow::ensure!(!cancelled(), "Antigravity session lookup was cancelled");
    let reason = match matches.as_slice() {
        [home] if complete => return Ok((*home).clone()),
        [_, _, ..] => "was found in multiple homes",
        _ if !complete => "could not be resolved because lookup coverage was incomplete",
        _ => "was not found",
    };
    let checked = homes
        .entries
        .iter()
        .map(|(_, home)| display(&home.path))
        .collect::<Vec<_>>()
        .join(", ");
    warnings.insert(0, format!(
        "Antigravity conversation {id} {reason}; checked homes: {checked}. Pass --home HOME to choose explicitly."
    ));
    bail!("{}", warnings.join("\n"))
}

fn contains_conversation(home: &Home, id: &str) -> Result<bool, String> {
    let directory = home.target.join(APP_DIR).join("conversations");
    let mut result = Ok(false);
    for extension in ["db", "pb"] {
        let file = directory.join(format!("{id}.{extension}"));
        match fs::metadata(&file) {
            Ok(meta) if meta.is_file() => return Ok(true),
            Ok(_) => {}
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
            Err(e) => result = Err(format!("Could not inspect {}: {e}", display(&file))),
        }
    }
    result
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::test_env::{EnvVarGuard, lock_env};
    use std::os::unix::fs::symlink;

    #[test]
    fn a_negative_home_that_changes_after_its_probe_invalidates_uniqueness() {
        const ID: &str = "2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f";
        let _env = lock_env();
        for absent_native in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let _home = EnvVarGuard::set("HOME", root.path());
            let file = std::path::Path::new(APP_DIR)
                .join("conversations")
                .join(format!("{ID}.pb"));
            let winner = root.path().join(".gemini-winner");
            let replacement = root.path().join("replacement");
            for base in [&winner, &replacement] {
                let path = base.join(&file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, b"example").unwrap();
            }
            let route = if absent_native {
                root.path().join(".gemini")
            } else {
                let route = root.path().join(".gemini-other");
                fs::create_dir(root.path().join("original")).unwrap();
                symlink(root.path().join("original"), &route).unwrap();
                route
            };
            let error = lookup(ID, &|| false, &mut |done, total| {
                if done == total {
                    if absent_native {
                        fs::rename(&replacement, &route).unwrap();
                    } else {
                        fs::remove_file(&route).unwrap();
                        symlink(&replacement, &route).unwrap();
                    }
                }
            })
            .err()
            .unwrap()
            .to_string();
            assert!(
                error.contains("coverage was incomplete") && error.contains("--home"),
                "{error}"
            );
            assert!(error.contains("home changed since selection"), "{error}");
            let retry = lookup(ID, &|| false, &mut |_, _| {}).err().unwrap();
            assert!(retry.to_string().contains("multiple homes"));
        }
    }
}
