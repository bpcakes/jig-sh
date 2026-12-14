//! Rust, Go, and Node.js runtime checks and their version probes.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use jig_context::RepoContext;
use jig_owned_process::{
    OwnedProcessTreeError, ProcessTreeCleanup, run_owned_process_tree_with_output_and_cleanup,
};
use serde_json::{Value, json};

use super::check::{DoctorCheck, check};
use super::environment::{DoctorEnvironment, DoctorProcessControl};
use super::programs::resolve_program;
use super::sqlx_driver_probe::sanitized_probe_search_path;
use super::version_authority::{
    NumericVersion, cargo_rust_version_authority, numeric_version_authority, parse_numeric_version,
    select_go_module_version_requirement,
};

const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) fn rust_runtime_check(
    ctx: &RepoContext,
    environment: &DoctorEnvironment,
    process_control: DoctorProcessControl<'_>,
) -> Option<DoctorCheck> {
    let authority_path = ctx.root().join("Cargo.toml");
    let required = match cargo_rust_version_authority(&authority_path) {
        Ok(Some(required)) => required,
        Ok(None) => return None,
        Err(reason) => {
            return Some(invalid_version_authority(
                "rust_runtime",
                "Rust runtime",
                &authority_path,
                reason,
                "Correct the root Cargo.toml rust-version authority, then run `scripts/jig doctor`.",
            ));
        }
    };
    Some(Runtime::Rust.verify(
        ctx.root(),
        environment,
        process_control,
        &authority_path,
        required,
    ))
}

pub(super) fn node_runtime_check(
    ctx: &RepoContext,
    environment: &DoctorEnvironment,
    process_control: DoctorProcessControl<'_>,
) -> Option<DoctorCheck> {
    if ctx.frontend_apps().is_empty() {
        return None;
    }
    let authority_path = ctx.root().join(".node-version");
    let required = match numeric_version_authority(&authority_path, "Node", false, "24.19.0") {
        Ok(Some(required)) => required,
        Ok(None) => return None,
        Err(reason) => {
            return Some(invalid_version_authority(
                "node_runtime",
                "Node runtime",
                &authority_path,
                reason,
                "Replace `.node-version` with one exact numeric version, then run `scripts/jig doctor`.",
            ));
        }
    };
    Some(Runtime::Node.verify(
        ctx.root(),
        environment,
        process_control,
        &authority_path,
        required,
    ))
}

pub(super) fn go_runtime_check(
    ctx: &RepoContext,
    environment: &DoctorEnvironment,
    process_control: DoctorProcessControl<'_>,
) -> Option<DoctorCheck> {
    let authority_paths = match ctx.go_module_authority_paths() {
        Ok(paths) => paths,
        Err(error) => {
            return Some(
                check(
                    "go_runtime",
                    "Go runtime",
                    true,
                    false,
                    "invalid authority",
                    format!("Could not resolve Go module authority: {error}"),
                )
                .with_fix(
                    "Correct the repository component roots, then rerun `scripts/jig doctor`.",
                )
                .with_data(json!({
                    "authority": "",
                    "authorities": [],
                })),
            );
        }
    };
    if authority_paths.is_empty() {
        return None;
    }
    let authorities = authority_paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>();
    let (authority_path, requirement) = match select_go_module_version_requirement(&authority_paths)
    {
        Ok(Some(selected)) => selected,
        Ok(None) => return None,
        Err(error) => {
            return Some(
                check(
                    "go_runtime",
                    "Go runtime",
                    true,
                    false,
                    "invalid authority",
                    error.reason,
                )
                .with_fix(&format!(
                    "Correct or restore {}, then rerun scripts/jig doctor.",
                    error.path.display()
                ))
                .with_data(json!({
                    "authority": error.path.display().to_string(),
                    "authorities": authorities,
                })),
            );
        }
    };
    Some(Runtime::Go(&authorities).verify(
        ctx.root(),
        environment,
        process_control,
        &authority_path,
        requirement.numeric,
    ))
}

enum Runtime<'a> {
    Rust,
    Node,
    Go(&'a [String]),
}

impl Runtime<'_> {
    fn verify(
        &self,
        root: &Path,
        environment: &DoctorEnvironment,
        control: DoctorProcessControl<'_>,
        authority: &Path,
        required: NumericVersion,
    ) -> DoctorCheck {
        let (id, name, program) = match self {
            Self::Rust => ("rust_runtime", "Rust", "rustc"),
            Self::Node => ("node_runtime", "Node", "node"),
            Self::Go(_) => ("go_runtime", "Go", "go"),
        };
        let label = format!("{name} runtime");
        let failure = |status: &str, detail: String, fix: Option<&str>| {
            let result = check(id, &label, true, false, status, detail).with_optional_fix(fix);
            // Go only reports module authorities once it has an actual version.
            match self {
                Self::Go(_) => result,
                _ => result.with_data(version_data(authority, required, None)),
            }
        };
        let Some(resolution) = resolve_program(root, program, environment.search_path.as_deref())
        else {
            return failure(
                "missing",
                format!(
                    "{name} {required} or newer is required, but {program} was not found on PATH"
                ),
                Some(&self.install_fix(required)),
            );
        };
        let unverified = |reason: &str, fix| {
            failure(
                "unverified",
                format!("Could not verify {name} {required} or newer ({reason})"),
                fix,
            )
        };
        if let Some(reason) = control.unavailable_reason {
            let fix = match self {
                Self::Rust => Some("Run `scripts/jig doctor` again before starting Rust work."),
                Self::Node => Some("Run `scripts/jig doctor` again before starting frontend work."),
                Self::Go(_) => None,
            };
            return unverified(reason, fix);
        }
        let actual = match self.probe(&resolution.path, root, environment, control.cancellation) {
            Ok(actual) => actual,
            Err(reason) => {
                let fix = match self {
                    Self::Rust => {
                        "Run `rustc --version`, correct the active toolchain, then rerun `scripts/jig doctor`."
                    }
                    Self::Node => {
                        "Run `node --version`, correct the active runtime, then rerun `scripts/jig doctor`."
                    }
                    Self::Go(_) => {
                        "Run go version, correct the active toolchain, then rerun scripts/jig doctor."
                    }
                };
                return unverified(&reason, Some(fix));
            }
        };
        let compatible = actual >= required;
        let mut data = version_data(authority, required, Some(actual));
        let detail = match self {
            Self::Go(authorities) => {
                data["authorities"] = json!(authorities);
                format!("Go {actual} is active; this repository requires {required} or newer")
            }
            _ if compatible => format!("{name} {actual} satisfies the required version {required}"),
            _ => format!(
                "{name} {actual} is active, but this repository requires {required} or newer"
            ),
        };
        let status = if compatible {
            "compatible"
        } else {
            "incompatible"
        };
        let result = check(id, &label, true, compatible, status, detail).with_data(data);
        if compatible {
            result
        } else {
            result.with_fix(&self.install_fix(required))
        }
    }

    fn probe(
        &self,
        executable: &Path,
        root: &Path,
        environment: &DoctorEnvironment,
        cancellation: Option<&dyn Fn() -> bool>,
    ) -> Result<NumericVersion, String> {
        let home = environment.home.as_deref();
        let (argument, invocation, captured_home) = match self {
            Self::Rust => ("--version", "rustc --version", home),
            Self::Node => ("--version", "node --version", None),
            Self::Go(_) => ("version", "go version", home),
        };
        let stdout = version_probe_stdout(
            executable,
            &[argument],
            invocation,
            root,
            environment,
            captured_home,
            cancellation,
        )?;
        let mut tokens = stdout.split_ascii_whitespace();
        let version = match self {
            Self::Rust => {
                if tokens.next() != Some("rustc") {
                    return Err("rustc --version returned an invalid product name".into());
                }
                tokens
                    .next()
                    .and_then(|version| parse_numeric_version(version, false, false))
            }
            Self::Node => tokens
                .next()
                .and_then(|version| parse_numeric_version(version, true, false))
                .filter(|_| tokens.next().is_none()),
            Self::Go(_) => {
                if tokens.next() != Some("go") || tokens.next() != Some("version") {
                    return Err("go version returned an invalid product name".into());
                }
                tokens
                    .next()
                    .and_then(|token| token.strip_prefix("go"))
                    .and_then(|version| parse_numeric_version(version, false, false))
            }
        };
        version.ok_or_else(|| format!("{invocation} returned an invalid version"))
    }

    fn install_fix(&self, required: NumericVersion) -> String {
        match self {
            Self::Rust => format!(
                "Activate Rust {required} or newer with rustup, then run `scripts/jig doctor`."
            ),
            Self::Go(_) => format!(
                "Install or activate Go {required} or newer, then run `scripts/jig doctor`."
            ),
            Self::Node => format!(
                "Activate Node {required} or newer with your version manager, then run `scripts/jig doctor`."
            ),
        }
    }
}

pub(super) fn invalid_version_authority(
    id: &str,
    label: &str,
    path: &Path,
    reason: String,
    fix: &str,
) -> DoctorCheck {
    check(id, label, true, false, "invalid authority", reason)
        .with_fix(fix)
        .with_data(json!({ "authority": path.display().to_string() }))
}

pub(super) fn version_data(
    authority: &Path,
    required: impl std::fmt::Display,
    actual: Option<NumericVersion>,
) -> Value {
    json!({
        "authority": authority.display().to_string(),
        "required": required.to_string(),
        "actual": actual.map(|version| version.to_string()),
    })
}

pub(super) fn version_probe_stdout(
    executable: &Path,
    arguments: &[&str],
    invocation: &str,
    root: &Path,
    environment: &DoctorEnvironment,
    captured_home: Option<&OsStr>,
    cancellation: Option<&dyn Fn() -> bool>,
) -> std::result::Result<String, String> {
    let temp = tempfile::tempdir()
        .map_err(|_| "could not create an isolated probe directory".to_string())?;
    let home = captured_home.unwrap_or_else(|| temp.path().as_os_str());
    let mut command = Command::new(executable);
    command
        .args(arguments)
        .current_dir(root)
        .env_clear()
        .env("NO_COLOR", "1")
        .env("LC_ALL", "C")
        .env("HOME", home)
        .env("TMPDIR", temp.path())
        .env("TMP", temp.path())
        .env("TEMP", temp.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(path) = sanitized_probe_search_path(root, executable) {
        command.env("PATH", path);
    }
    for (key, value) in &environment.probe_environment {
        command.env(key, value);
    }

    let output = run_owned_process_tree_with_output_and_cleanup(
        &mut command,
        VERSION_PROBE_TIMEOUT,
        ProcessTreeCleanup::BestEffort,
        || cancellation.is_some_and(|cancelled| cancelled()),
    )
    .map_err(|error| version_probe_reason(&error).to_string())?;
    let stdout = output
        .stdout
        .ok_or_else(|| "the version probe output was not captured".to_string())?;
    let stderr = output
        .stderr
        .ok_or_else(|| "the version probe output was not captured".to_string())?;
    if !stdout.complete || !stderr.complete {
        return Err("the version probe output capture did not complete".into());
    }
    if stdout.truncated || stderr.truncated {
        return Err("the version probe output exceeded the diagnostic capture limit".into());
    }
    if !output.status.success() {
        return Err(format!("{invocation} exited with status {}", output.status));
    }
    Ok(stdout.to_string_lossy().trim().to_string())
}

const fn version_probe_reason(error: &OwnedProcessTreeError) -> &'static str {
    match error {
        OwnedProcessTreeError::Start(_) => "the version probe could not start",
        OwnedProcessTreeError::TimedOut => "the version probe timed out",
        OwnedProcessTreeError::CancelledBeforeStart => "the version probe was cancelled",
        OwnedProcessTreeError::Cancelled => "the version probe was cancelled",
        OwnedProcessTreeError::OutputLimitExceeded(_) => {
            "the version probe output exceeded the diagnostic capture limit"
        }
        OwnedProcessTreeError::Await => "the version probe could not be awaited",
        OwnedProcessTreeError::Cleanup(_) => {
            "the version probe process tree could not be cleaned up safely"
        }
    }
}
