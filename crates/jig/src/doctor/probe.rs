//! Isolated, bounded execution for doctor version and SQLx driver checks.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;
use std::{env, fs};

use jig_owned_process::{
    OwnedProcessTreeError, ProcessTreeCleanup, run_owned_process_tree_with_output_and_cleanup,
};

use super::environment::DoctorEnvironment;

const OUTPUT_LIMIT: &str = "output exceeded the diagnostic capture limit";

pub(super) struct ProbeRunner<'a> {
    root: &'a Path,
    environment: &'a DoctorEnvironment,
    cancellation: Option<&'a dyn Fn() -> bool>,
    timeout: Duration,
}

pub(super) enum ProbeKind<'a> {
    Version { captured_home: Option<&'a OsStr> },
    SqlxDriver,
}

impl<'a> ProbeRunner<'a> {
    pub(super) const fn new(
        root: &'a Path,
        environment: &'a DoctorEnvironment,
        cancellation: Option<&'a dyn Fn() -> bool>,
    ) -> Self {
        Self {
            root,
            environment,
            cancellation,
            timeout: Duration::from_secs(5),
        }
    }

    pub(super) fn captured_home(&self) -> Option<&OsStr> {
        self.environment.home.as_deref()
    }

    #[cfg(all(test, unix))]
    pub(super) const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The caller interprets the exit status. SQLx can confirm driver support
    /// by rejecting a deliberately invalid connection option.
    pub(super) fn run(
        &self,
        executable: &Path,
        kind: ProbeKind<'_>,
        configure: impl FnOnce(&mut Command, &Path) -> Result<(), String>,
    ) -> Result<Output, String> {
        let temp = tempfile::tempdir()
            .map_err(|_| "could not create an isolated probe directory".to_string())?;
        let scratch = temp.path();
        let (label, cwd, home) = match kind {
            ProbeKind::Version { captured_home } => (
                "version",
                self.root,
                captured_home.unwrap_or(scratch.as_os_str()),
            ),
            ProbeKind::SqlxDriver => ("driver", scratch, scratch.as_os_str()),
        };
        let mut command = Command::new(executable);
        configure(&mut command, scratch)?;
        command
            .current_dir(cwd)
            .env_clear()
            .env("NO_COLOR", "1")
            .env("LC_ALL", "C")
            .env("HOME", home)
            .env("TMPDIR", scratch)
            .env("TMP", scratch)
            .env("TEMP", scratch)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(path) = sanitized_probe_search_path(self.root, executable) {
            command.env("PATH", path);
        }
        for (key, value) in &self.environment.probe_environment {
            command.env(key, value);
        }

        let failure = |reason: &str| format!("the {label} probe {reason}");
        let output = run_owned_process_tree_with_output_and_cleanup(
            &mut command,
            self.timeout,
            ProcessTreeCleanup::BestEffort,
            || self.cancellation.is_some_and(|cancelled| cancelled()),
        )
        .map_err(|error| failure(probe_reason(&error)))?;
        let (Some(stdout), Some(stderr)) = (output.stdout, output.stderr) else {
            return Err(failure("output was not captured"));
        };
        if !stdout.complete || !stderr.complete {
            return Err(failure("output capture did not complete"));
        }
        if stdout.truncated || stderr.truncated {
            return Err(failure(OUTPUT_LIMIT));
        }
        Ok(Output {
            status: output.status,
            stdout: stdout.bytes,
            stderr: stderr.bytes,
        })
    }
}

const fn probe_reason(error: &OwnedProcessTreeError) -> &'static str {
    match error {
        OwnedProcessTreeError::Start(_) => "could not start",
        OwnedProcessTreeError::TimedOut => "timed out",
        OwnedProcessTreeError::CancelledBeforeStart | OwnedProcessTreeError::Cancelled => {
            "was cancelled"
        }
        OwnedProcessTreeError::OutputLimitExceeded(_) => OUTPUT_LIMIT,
        OwnedProcessTreeError::Await => "could not be awaited",
        OwnedProcessTreeError::Cleanup(_) => "process tree could not be cleaned up safely",
    }
}

fn sanitized_probe_search_path(root: &Path, executable: &Path) -> Option<OsString> {
    let root = fs::canonicalize(root).ok()?;
    let executable = fs::canonicalize(executable).ok()?;
    let directory = executable.parent()?;
    if !directory.is_absolute() || directory.starts_with(root) {
        return None;
    }
    env::join_paths([directory]).ok()
}
