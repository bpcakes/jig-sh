use std::ffi::OsString;
use std::path::Path;

use anyhow::{Context, Result, bail};
use jig_agents::agent_provider::{
    AgentProvider, Discovery, HomeInspection, InspectionMode, PreparedLaunch,
};
use jig_agents::selection::Reservation;
use jig_agents_tui::{ConfigurationHome, Home, HomeUpdate, InspectionSource};

use super::output::{Render, emit};

mod automatic;
mod resume;

pub(super) use resume::{ResumeProvider, resume};

pub(super) fn homes<P: AgentProvider>(
    provider: &P,
    usage: bool,
    json: bool,
    output: Render,
) -> Result<()> {
    if usage && !P::METADATA.usage {
        bail!(
            "{} does not support subscription usage inspection",
            P::METADATA.name
        );
    }
    let progress = if !json && (usage || P::METADATA.inspect_on_list) {
        jig_execution::progress::CliProgress::new(P::METADATA.homes_command)
    } else {
        jig_execution::progress::CliProgress::disabled(P::METADATA.homes_command)
    };
    progress.header(format!("inspect local {} homes", P::METADATA.name));
    let report = super::home_picker::supervise(|cancelled| {
        provider.homes_report(usage, &cancelled, &mut |done, total| {
            progress.step("inspect homes", format!("{done}/{total}"));
        })
    });
    let report = progress.log_blocked_on_err(report)?;
    progress.done(format!(
        "inspected {} {} homes",
        report["homes"].as_array().map_or(0, Vec::len),
        P::METADATA.name
    ));
    emit(json, output, &report)
}

pub(super) fn launch<P: AgentProvider>(
    provider: &P,
    home: Option<&Path>,
    args: &[OsString],
    auto_select: bool,
    dry_run: bool,
    json: bool,
    output: Render,
) -> Result<()> {
    validate_output::<P>("launch", dry_run, json)?;
    if auto_select {
        if home.is_some() {
            bail!("--auto cannot be combined with HOME");
        }
        return automatic::launch(provider, args, dry_run, json, output);
    }
    let home = match home {
        Some(path) => provider.resolve(path)?,
        None if json => bail!(
            "Pass a {} HOME or --auto when using --json; use `jig {} homes --json` to list homes",
            P::METADATA.name,
            P::METADATA.command
        ),
        None => {
            let Some(home) = select(provider)? else {
                return Ok(());
            };
            home
        }
    };
    finish::<P>(provider.prepare(&home, args)?, dry_run, json, output)
}

fn validate_output<P: AgentProvider>(action: &str, dry_run: bool, json: bool) -> Result<()> {
    if json && !dry_run {
        bail!(
            "--json can be used with `jig {} {action}` only when --dry-run is present",
            P::METADATA.command
        );
    }
    Ok(())
}

fn finish<P: AgentProvider>(
    prepared: PreparedLaunch,
    dry_run: bool,
    json: bool,
    output: Render,
) -> Result<()> {
    if dry_run {
        return emit(json, output, &prepared.report);
    }
    let mut prepared = prepared;
    if let Some(check) = prepared.launch_check.take() {
        crate::signal_supervision::supervise(
            "Agent executable check could not start signal supervision",
            "Agent executable check could not retire safely",
            |cancelled| check(prepared.command.get_program(), &cancelled),
        )?;
    }
    handoff::<P>(prepared, None)
}

fn rollback_failure(reservation: Option<Reservation>, error: anyhow::Error) -> anyhow::Error {
    if let Some(reservation) = reservation
        && let Err(rollback) = reservation.rollback()
    {
        return error.context(format!(
            "Could not roll back the automatic launch reservation ({rollback:#}). The home may count as recently launched for up to five minutes. Original error"
        ));
    }
    error
}

fn handoff<P: AgentProvider>(
    mut prepared: PreparedLaunch,
    reservation: Option<Reservation>,
) -> Result<()> {
    let outcome = crate::agent_launch::launch(&mut prepared.command, P::METADATA.name, || {
        prepared.error_context
    });
    match outcome {
        // A nonzero child exit still represents a session that started.
        Err(error) if crate::exit::CliExit::of(&error).is_none() => {
            Err(rollback_failure(reservation, error))
        }
        launched => {
            if let Some(reservation) = reservation {
                reservation.commit();
            }
            launched
        }
    }
}

fn select<P: AgentProvider>(provider: &P) -> Result<Option<P::Home>> {
    let command = format!("jig {} launch", P::METADATA.command);
    jig_tui::require_terminal(
        &command,
        &format!(
            "pass HOME explicitly or use --auto (see `jig {} homes`)",
            P::METADATA.command
        ),
    )?;
    // Discovery is synchronous and owns no children. Keep normal signal delivery
    // during the scan, then supervise the picker and its inspection worker.
    select_with(provider, |entries, source, warnings| {
        super::home_picker::supervise(|cancelled| {
            jig_agents_tui::select_provider_with_cancellation(
                &format!("{} Home Picker", P::METADATA.name),
                &command,
                entries,
                warnings,
                source,
                P::METADATA.subscription_bucket,
                cancelled,
            )
        })
    })
}

fn no_homes_error<'a, P: AgentProvider>(warnings: impl Iterator<Item = &'a str>) -> anyhow::Error {
    let mut lines = vec![format!(
        "No {} homes are available to select. Pass HOME explicitly or check `jig {} homes`.",
        P::METADATA.name,
        P::METADATA.command
    )];
    lines.extend(warnings.map(jig_tui::sanitize_text));
    anyhow::anyhow!(lines.join("\n"))
}

fn select_with<P: AgentProvider>(
    provider: &P,
    pick: impl FnOnce(
        Vec<ConfigurationHome>,
        Option<PickerInspection>,
        Vec<String>,
    ) -> Result<Option<usize>>,
) -> Result<Option<P::Home>> {
    let Discovery {
        choices,
        warnings,
        inspection,
    } = provider.discover(InspectionMode::Interactive)?;
    if choices.is_empty() {
        return Err(no_homes_error::<P>(warnings.iter().map(String::as_str)));
    }
    let (selections, entries): (Vec<_>, Vec<_>) = choices
        .into_iter()
        .map(|choice| {
            (
                choice.selection,
                ConfigurationHome {
                    home: Home {
                        path: choice.path,
                        name: choice.name,
                        current: choice.current,
                    },
                    details: choice.details,
                },
            )
        })
        .unzip();
    let selected = pick(
        entries,
        inspection.map(|source| PickerInspection { source }),
        warnings,
    )?;
    selected
        .map(|index| {
            let home = selections
                .get(index)
                .context("Home picker returned an unknown configuration")?;
            provider.revalidate(home)
        })
        .transpose()
}

struct PickerInspection {
    source: Box<dyn HomeInspection>,
}

impl InspectionSource for PickerInspection {
    fn error_blocks_handoff(&self) -> bool {
        self.source.error_blocks_handoff()
    }

    fn inspect(
        &self,
        emit: &mut dyn FnMut(HomeUpdate) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        self.source.inspect(
            &mut |index, details| emit(HomeUpdate { index, details }),
            cancelled,
        )
    }
}

#[cfg(test)]
mod tests;
