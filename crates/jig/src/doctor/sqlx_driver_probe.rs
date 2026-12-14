//! Probing the installed SQLx CLI for its compiled-in drivers.

use std::fs;
use std::path::{Path, PathBuf};

use super::cargo_sqlx::path_has_symlink_or_reparse_component;
use super::probe::{ProbeKind, ProbeRunner};
use super::programs::{ProgramOrigin, ProgramResolution, program_has_explicit_path};
use super::shell_analysis::executable_basename;
use super::sqlx_driver::SqlxDriver;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum SqlxDriverProbe {
    Compatible,
    Incompatible,
    Indeterminate(String),
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum SqlxProbeStyle {
    CargoSubcommand,
    Direct,
}

pub(super) fn probe_sqlx_driver(
    executable: &Path,
    style: SqlxProbeStyle,
    driver: SqlxDriver,
    runner: &ProbeRunner<'_>,
) -> SqlxDriverProbe {
    let output = runner.run(executable, ProbeKind::SqlxDriver, |command, scratch| {
        let migrations = scratch.join("migrations");
        fs::create_dir(&migrations)
            .map_err(|_| "could not create an isolated migration source".to_string())?;
        if style == SqlxProbeStyle::CargoSubcommand {
            // Cargo subcommand shims receive the subcommand name as argv[1].
            command.arg("sqlx");
        }
        command
            .args(["migrate", "info", "--source"])
            .arg(migrations)
            .arg("--no-dotenv")
            .args(["--database-url", driver.probe_url()]);
        Ok(())
    });
    match output {
        Ok(output) => classify_sqlx_driver_probe(
            driver,
            output.status.success(),
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        ),
        Err(reason) => SqlxDriverProbe::Indeterminate(reason),
    }
}

pub(super) fn classify_sqlx_driver_probe(
    driver: SqlxDriver,
    success: bool,
    stdout: &str,
    stderr: &str,
) -> SqlxDriverProbe {
    let output = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    if output.contains("no driver found for url scheme") {
        return SqlxDriverProbe::Incompatible;
    }
    let postgres_driver_rejected_sslmode = driver == SqlxDriver::Postgres
        && output.lines().any(|line| {
            line.contains("jig-doctor-invalid")
                && (line.contains("sslmode") || line.contains("ssl_mode"))
                && (line.contains("unknown value") || line.contains("invalid value"))
        });
    if success || postgres_driver_rejected_sslmode {
        return SqlxDriverProbe::Compatible;
    }
    SqlxDriverProbe::Indeterminate("cargo-sqlx returned an unexpected result".into())
}

pub(super) fn sqlx_probe_style(program: &str) -> Option<SqlxProbeStyle> {
    let basename = executable_basename(program)?;
    if basename.eq_ignore_ascii_case("cargo-sqlx") {
        Some(SqlxProbeStyle::CargoSubcommand)
    } else if basename.eq_ignore_ascii_case("sqlx") {
        Some(SqlxProbeStyle::Direct)
    } else {
        None
    }
}

pub(super) fn trusted_sqlx_probe_executable(
    root: &Path,
    program: &str,
    resolution: &ProgramResolution,
) -> Option<PathBuf> {
    if !bare_sqlx_probe_program(program) {
        return None;
    }
    trusted_bare_path_executable(root, resolution)
}

fn trusted_bare_path_executable(root: &Path, resolution: &ProgramResolution) -> Option<PathBuf> {
    let ProgramOrigin::SearchPath { entry } = &resolution.origin else {
        return None;
    };
    if entry.as_os_str().is_empty() || !entry.is_absolute() {
        return None;
    }
    let root = fs::canonicalize(root).ok()?;
    if entry.starts_with(&root) || resolution.path.starts_with(&root) {
        return None;
    }
    if path_has_symlink_or_reparse_component(&resolution.path)? {
        return None;
    }
    let entry = fs::canonicalize(entry).ok()?;
    let executable = fs::canonicalize(&resolution.path).ok()?;
    if entry.starts_with(&root) || executable.starts_with(&root) {
        return None;
    }
    Some(executable)
}

fn bare_sqlx_probe_program(program: &str) -> bool {
    if program_has_explicit_path(program) {
        return false;
    }
    matches!(program, "sqlx" | "cargo-sqlx")
}
