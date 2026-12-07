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
        let file = home
            .path
            .join(APP_DIR)
            .join("conversations")
            .join(format!("{id}.db"));
        match fs::metadata(&file) {
            Ok(meta) if meta.is_file() => matches.push(home),
            Ok(_) => {}
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
            Err(e) => {
                complete = false;
                warnings.push(format!("Could not inspect {}: {e}", display(&file)));
            }
        }
        progress(i + 1, total);
    }
    anyhow::ensure!(!cancelled(), "Antigravity session lookup was cancelled");
    let reason = match matches.as_slice() {
        [home] if complete => return home.validate(),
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
