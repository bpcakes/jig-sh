use std::ffi::OsStr;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use jig_owned_process::run_owned_process_tree_with_output;

// Older agy versions accept --gemini_dir while still taking the login from
// the shared OS keyring. Refuse an alternate launch before that can happen.
pub(super) fn check_file_storage(
    binary: &OsStr,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<()> {
    let version = installed(binary, cancelled)?;
    ensure!(
        version.is_some_and(|v| v >= [1, 5, 16]),
        "Alternate Antigravity profiles need agy 1.5.16 or later for isolated file login; check agy --version or JIG_AGY_BIN"
    );
    Ok(())
}

pub(super) fn check_usage(binary: &OsStr, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<()> {
    ensure!(
        installed(binary, cancelled)?.is_some_and(|v| v >= [1, 5, 22]),
        "Antigravity quota inspection needs agy 1.5.22 or later; check agy --version or JIG_AGY_BIN"
    );
    Ok(())
}

fn installed(binary: &OsStr, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<Option<[u32; 3]>> {
    let mut command = Command::new(binary);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let output =
        run_owned_process_tree_with_output(&mut command, Duration::from_secs(3), cancelled)
            .context("Could not check the agy executable version")?;
    Ok(output
        .stdout
        .filter(|s| output.status.success() && s.complete && !s.truncated)
        .and_then(|s| parse_version(&s.bytes)))
}

fn parse_version(bytes: &[u8]) -> Option<[u32; 3]> {
    let mut parts = std::str::from_utf8(bytes).ok()?.trim().split('.');
    let version = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(version)
}
