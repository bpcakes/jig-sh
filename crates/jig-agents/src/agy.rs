//! Antigravity launch profiles. The native CLI owns all authentication.
use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::Result;
use serde_json::{Value, json};

use crate::agent_provider::{
    AgentProvider, Choice, Discovery, HomeInspection, InspectionMode, LaunchCheck, Metadata,
    PreparedLaunch, SessionProvider, inspection_is_partial,
};

mod arguments;
mod home;
mod resume;
mod usage;
mod version;

pub use arguments::{validate_launch_args, validate_resume_args};
pub use home::Home;
pub use resume::normalize_session_id;

pub struct Agy;

fn native_command(binary: &OsStr) -> Command {
    let mut command = Command::new(binary);
    // agy subcommands interpret these routing overrides inconsistently.
    command
        .env_remove("ANTIGRAVITY_GEMINI_DIR")
        .env_remove("ANTIGRAVITY_APP_DATA_DIR");
    command
}

// A configured executable can be a Bash wrapper. Keep structured output
// independent of shell startup files without changing the user session.
fn owned_probe(mut command: Command) -> Command {
    jig_owned_process::sanitize_bash_environment(&mut command);
    command
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    command
}

impl AgentProvider for Agy {
    type Home = Home;
    const METADATA: Metadata = Metadata {
        command: "agy",
        homes_command: "agy homes",
        name: "Antigravity",
        executable: "agy",
        executable_env: "JIG_AGY_BIN",
        usage: true,
        inspect_on_list: false,
        subscription_bucket: Some(usage::SUBSCRIPTION),
    };

    fn resolve(&self, input: &Path) -> Result<Home> {
        home::resolve(input)
    }

    fn discover(&self, mode: InspectionMode) -> Result<Discovery<Home>> {
        self.discover_with_cancellation(mode, &|| false)
    }

    fn discover_with_cancellation(
        &self,
        mode: InspectionMode,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Discovery<Home>> {
        if mode == InspectionMode::Headless
            && let Some(key) = usage::auth_override()
        {
            anyhow::bail!(
                "Automatic subscription selection is unavailable while {key} is set; pass HOME explicitly"
            );
        }
        let homes = home::discover(cancelled)?;
        let warnings = homes.warning_messages();
        let inspection = usage::Inspection(homes.logins.iter().map(|(_, h)| h.clone()).collect());
        let choices = homes
            .logins
            .into_iter()
            .map(|(name, home)| Choice {
                path: home.path().to_owned(),
                current: home.is_native(),
                auto_excluded: false,
                name,
                details: vec![(
                    "Configuration".into(),
                    if home.is_native() {
                        "Native default"
                    } else {
                        "Isolated file login"
                    }
                    .into(),
                )],
                selection: home,
            })
            .collect();
        Ok(Discovery {
            choices,
            warnings,
            inspection: Some(Box::new(inspection)),
        })
    }

    fn revalidate(&self, home: &Home) -> Result<Home> {
        home.validate()
    }

    fn prepare(&self, home: &Home, args: &[OsString]) -> Result<PreparedLaunch> {
        validate_launch_args(args)?;
        let home = home.validate()?;
        let mut command = home.command();
        command.args(args);
        let bin = command.get_program();
        let representation_lossy = home.path().to_str().is_none()
            || bin.to_str().is_none()
            || command.get_args().any(|arg| arg.to_str().is_none());
        let report = json!({
            "schema_version": 1,
            "ok": true,
            "command": "agy launch",
            "dry_run": true,
            "home": home.path().to_string_lossy(),
            "default_config": home.is_native(),
            "agy_bin": bin.to_string_lossy(),
            "args": command.get_args().map(|arg| arg.to_string_lossy()).collect::<Vec<_>>(),
            "representation_lossy": representation_lossy,
        });
        let launch_check: Option<LaunchCheck> =
            if home.is_native() && home.resolved_session.is_none() {
                None
            } else {
                Some(Box::new(move |binary, cancelled| {
                    if !home.is_native() {
                        version::check_file_storage(binary, cancelled)?;
                    }
                    if let Some(session) = &home.resolved_session {
                        session.verify(cancelled)?;
                    } else {
                        home.validate()?;
                    }
                    Ok(())
                }))
            };
        Ok(PreparedLaunch {
            launch_check,
            command,
            report,
            error_context: "Failed to launch Antigravity; install agy or set JIG_AGY_BIN".into(),
        })
    }

    fn homes_report(
        &self,
        include_usage: bool,
        cancelled: &(dyn Fn() -> bool + Sync),
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Value> {
        let homes = home::discover(cancelled)?;
        let warnings = homes.warning_messages();
        let mut rows: Vec<_> = homes
            .logins
            .iter()
            .map(|(name, home)| {
                json!({
                    "name": name,
                    "path": home.path().to_string_lossy(),
                    "current": home.is_native(),
                    "default_config": home.is_native(),
                })
            })
            .collect();
        let mut partial = !warnings.is_empty();
        let lossy = homes.representation_lossy();
        if include_usage {
            let inspection = usage::Inspection(homes.logins.into_iter().map(|(_, h)| h).collect());
            let total = rows.len();
            let mut done = 0;
            inspection
                .inspect(
                    &mut |index, details| {
                        partial |= inspection_is_partial(&details);
                        rows[index]
                            .as_object_mut()
                            .expect("home row")
                            .extend(details.as_object().expect("inspection object").clone());
                        done += 1;
                        progress(done, total);
                        Ok(())
                    },
                    cancelled,
                )
                .map_err(anyhow::Error::msg)?;
            anyhow::ensure!(!cancelled(), "Antigravity usage inspection was cancelled");
        }
        Ok(json!({
            "schema_version": 1,
            "ok": true,
            "command": "agy homes",
            "outcome": if partial { "partial" } else { "complete" },
            "homes": rows,
            "warnings": warnings,
            "usage_included": include_usage,
            "representation_lossy": lossy,
        }))
    }
}

impl SessionProvider for Agy {
    fn resolve_session(
        &self,
        session: &str,
        cancelled: &(dyn Fn() -> bool + Sync),
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Home> {
        resume::lookup(session, cancelled, progress)
    }
}
