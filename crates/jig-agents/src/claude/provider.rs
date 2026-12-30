use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use anyhow::Result;
use serde_json::Value;

use crate::agent_provider::{
    AgentProvider, AutoIdentity, Choice, Discovery, HomeInspection, InspectionMode, Metadata,
    PreparedLaunch, SessionProvider,
};

pub struct Claude;

impl AgentProvider for Claude {
    type Home = super::Home;
    const METADATA: Metadata = Metadata {
        command: "claude",
        homes_command: "claude homes",
        name: "Claude",
        executable: "claude",
        executable_env: "JIG_CLAUDE_BIN",
        usage: true,
        inspect_on_list: false,
        subscription_bucket: Some(super::usage::SUBSCRIPTION_BUCKET),
    };

    fn resolve(&self, input: &Path) -> Result<Self::Home> {
        super::resolve_home(input)
    }

    fn discover(&self, mode: InspectionMode) -> Result<Discovery<Self::Home>> {
        let homes = super::discover_homes()?;
        Ok(discover_from_homes(homes, mode))
    }

    fn auto_identity(&self, choice: &Choice<Self::Home>) -> AutoIdentity {
        let home = &choice.selection;
        AutoIdentity {
            weight_name: crate::home_paths::home_name(&home.path),
            credential_mode: Some(if home.default_config {
                "native"
            } else {
                "explicit"
            }),
        }
    }

    fn revalidate(&self, home: &Self::Home) -> Result<Self::Home> {
        if home.default_config {
            Ok(home.clone())
        } else {
            super::validate_home(&home.path)
        }
    }

    fn is_auto_excluded(&self, home: &Self::Home) -> bool {
        super::inspect_auto_exclude(&home.path).0
    }

    fn prepare(&self, home: &Self::Home, args: &[OsString]) -> Result<PreparedLaunch> {
        let mut command = Command::new(Self::METADATA.executable());
        command.args(args);
        if home.default_config {
            command.env_remove(super::CONFIG_DIR_ENV);
        } else {
            command.env(super::CONFIG_DIR_ENV, &home.path);
        }
        Ok(PreparedLaunch {
            launch_check: None,
            report: super::command_dry_run_report(
                "claude launch",
                home,
                command.get_program(),
                args,
            ),
            command,
            error_context: "Failed to launch Claude; install claude or set JIG_CLAUDE_BIN".into(),
        })
    }

    fn homes_report(
        &self,
        usage: bool,
        cancelled: &(dyn Fn() -> bool + Sync),
        _progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Value> {
        let homes = super::discover_homes()?;
        if usage {
            super::usage::report(homes, cancelled)
        } else {
            Ok(homes.report())
        }
    }
}

impl SessionProvider for Claude {
    fn resolve_session(
        &self,
        session: &str,
        cancelled: &(dyn Fn() -> bool + Sync),
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Self::Home> {
        super::resolve_resume_home_with_cancellation(session, cancelled, progress)
    }
}

impl HomeInspection for super::usage::Inspection {
    fn error_blocks_handoff(&self) -> bool {
        true
    }

    fn inspect_selected(
        &self,
        indices: &[usize],
        emit: &mut dyn FnMut(usize, Value, crate::agent_provider::Retry) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        self.inspect_selected(Some(indices), emit, cancelled)
    }

    fn inspect(
        &self,
        emit: &mut dyn FnMut(usize, Value) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        self.inspect(emit, cancelled)
    }
}

pub(super) fn discover_from_homes(
    homes: super::Homes,
    mode: InspectionMode,
) -> Discovery<super::Home> {
    let (choices, warnings, inspection) = discover_with_inspection(homes, mode);
    Discovery {
        choices,
        warnings,
        inspection: Some(Box::new(inspection)),
    }
}

pub(super) fn discover_with_inspection(
    homes: super::Homes,
    mode: InspectionMode,
) -> (
    Vec<Choice<super::Home>>,
    Vec<String>,
    super::usage::Inspection,
) {
    let selections = homes.selections();
    let mut choices = Vec::with_capacity(selections.len());
    let mut inspected = Vec::with_capacity(selections.len());
    for (index, home) in selections.into_iter().enumerate() {
        let auto_excluded = homes.is_auto_excluded(&home);
        let mut details = vec![
            (
                "Configuration".into(),
                if home.default_config {
                    "Native default".into()
                } else {
                    "Explicit override".into()
                },
            ),
            (
                "CLAUDE_CONFIG_DIR".into(),
                if home.default_config {
                    "unset".into()
                } else {
                    home.path.to_string_lossy().into_owned()
                },
            ),
        ];
        if auto_excluded {
            details.push((
                "Auto selection".into(),
                format!("Excluded ({})", super::AUTO_EXCLUDE_MARKER),
            ));
        }
        // Interactive launches still inspect excluded homes for display; headless
        // `--auto` skips them so excluded accounts are never probed or delayed.
        if mode == InspectionMode::Interactive || !auto_excluded {
            inspected.push((index, home.clone()));
        }
        choices.push(Choice {
            name: format!(
                "{}{}",
                crate::home_paths::home_name(&home.path),
                if home.default_config {
                    " [default config]"
                } else {
                    ""
                }
            ),
            current: homes.is_current(&home),
            auto_excluded,
            path: home.path.clone(),
            selection: home,
            details,
        });
    }
    let inspection = if mode == InspectionMode::Headless {
        super::usage::Inspection::for_auto_selection(inspected, mode)
    } else {
        super::usage::Inspection::indexed(inspected, mode)
    };
    (choices, homes.warnings, inspection)
}
