use std::ffi::OsString;

use anyhow::{Result, bail};
use jig_agents::agent_provider::{AgentProvider, PreparedLaunch};
use jig_agents::selection::{Progress, Reservation};
use jig_execution::progress::CliProgress;
use serde_json::{Value, json};

use super::super::output::{Render, emit};

enum Preparation {
    Ready(Box<PreparedLaunch>, Option<Reservation>),
    NoEligibleHome(Value),
}

pub(super) fn launch<P: AgentProvider>(
    provider: &P,
    args: &[OsString],
    dry_run: bool,
    json_output: bool,
    output: Render,
) -> Result<()> {
    // Keep the reservation owned by one supervised operation until exec is ready.
    let preparation = crate::signal_supervision::supervise(
        "Automatic home selection could not start signal supervision",
        "Automatic home selection signal supervision could not retire safely",
        |cancelled| prepare(provider, args, dry_run, json_output, &cancelled),
    )?;
    // Stdout can block indefinitely. Retire signal supervision before writing
    // either preview so callers can still terminate a stalled writer.
    let (prepared, reservation) = match preparation {
        Preparation::Ready(prepared, reservation) => (prepared, reservation),
        Preparation::NoEligibleHome(report) => {
            return no_eligible_home::<P>(report, json_output, output);
        }
    };
    if !dry_run {
        return super::handoff::<P>(*prepared, reservation);
    }
    if json_output {
        return emit(true, output, &prepared.report);
    }
    let summary = format!(
        "{}\n{}",
        output(&prepared.report),
        summary(&prepared.report)
    );
    super::super::output::print_text(&summary)
}

fn prepare<P: AgentProvider>(
    provider: &P,
    args: &[OsString],
    dry_run: bool,
    json_output: bool,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Preparation> {
    let progress = CliProgress::for_human_output(P::METADATA.command, json_output).live();
    let log = |event| match event {
        Progress::Attempt {
            number,
            limit,
            budget,
        } => {
            if number == 1 {
                progress.header(format!("launch --auto | checking account usage ({}s inspection budget across all attempts, plus cleanup and agent runtime)", budget.as_secs_f64().round()));
            }
            progress.step(
                "inspect usage",
                format!(
                    "attempt {number}/{limit}, {:.1}s remaining",
                    budget.as_secs_f64()
                ),
            );
        }
        Progress::Waiting {
            completed,
            total,
            elapsed,
        } => {
            progress.step(
                "waiting for usage",
                format!(
                    "{completed}/{total} homes inspected after {}s on this attempt",
                    elapsed.as_secs()
                ),
            );
        }
        Progress::Retry { delay } => {
            progress.step(
                "usage unavailable",
                format!("no eligible home, retrying in {}ms", delay.as_millis()),
            );
        }
    };
    let (selection, reservation) =
        jig_agents::selection::select_for_launch(provider, cancelled, dry_run, &log)?;
    if selection.report["timed_out"] == true {
        progress.info("inspection timed out", "using only completed readings");
    }
    let Some(home) = selection.home else {
        progress.blocked("no eligible home, no session started");
        return Ok(Preparation::NoEligibleHome(selection.report));
    };
    if !json_output {
        let index = selection.report["selected_index"].as_u64().unwrap() as usize;
        let candidate = &selection.report["candidates"][index];
        let name = jig_tui::sanitize_text(candidate["name"].as_str().unwrap_or_default());
        let partial = if selection.report["partial"] == true {
            " (partial inspection)"
        } else {
            ""
        };
        let action = if dry_run {
            "preview only"
        } else {
            "preparing launch"
        };
        progress.done(format!("selected {name}{partial}, {action}"));
    }
    drop(progress);
    match prepare_selected(provider, &home, args, dry_run, selection.report, cancelled) {
        Ok(prepared) => Ok(Preparation::Ready(Box::new(prepared), reservation)),
        Err(error) => Err(super::rollback_failure(reservation, error)),
    }
}

fn prepare_selected<P: AgentProvider>(
    provider: &P,
    home: &P::Home,
    args: &[OsString],
    dry_run: bool,
    report: Value,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<PreparedLaunch> {
    if cancelled() {
        bail!("Automatic home selection was cancelled");
    }
    let mut prepared = provider.prepare(home, args)?;
    prepared.report["selection"] = report;
    if !dry_run && let Some(check) = prepared.launch_check.take() {
        check(prepared.command.get_program(), cancelled)?;
    }
    Ok(prepared)
}

fn no_eligible_home<P: AgentProvider>(
    report: Value,
    json_output: bool,
    output: Render,
) -> Result<()> {
    if !json_output && report["candidates"].as_array().is_some_and(Vec::is_empty) {
        let warnings = report["warnings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str);
        return Err(super::no_homes_error::<P>(warnings));
    }
    let message = no_eligible_home_message::<P>(&report);
    if json_output {
        emit(
            true,
            output,
            &json!({
                "ok": false,
                "schema_version": 1,
                "command": format!("{} launch", P::METADATA.command),
                "error": { "kind": "no_eligible_home", "message": message },
                "selection": report,
                "exit_status": 1,
            }),
        )?;
        return Err(crate::exit::CliExit::reported(1, message).into());
    }
    bail!("{}", format_human_no_eligible_home(&message, &report));
}

pub(super) fn no_eligible_home_message<P: AgentProvider>(report: &Value) -> String {
    let candidates = report["candidates"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut excluded_candidates = 0usize;
    let mut excluded_homes = std::collections::HashSet::new();
    for (index, candidate) in candidates.iter().enumerate() {
        if candidate["assessment"]["reason"] == "excluded" {
            excluded_candidates += 1;
            let key = candidate["path"]
                .as_str()
                .map_or_else(|| format!("#{index}"), str::to_owned);
            excluded_homes.insert(key);
        }
    }
    let excluded = excluded_homes.len();
    let name = P::METADATA.name;
    let command = P::METADATA.command;
    let mut message = if excluded > 0 && excluded_candidates == candidates.len() {
        let scope = if excluded == 1 {
            "the only discovered home is excluded from --auto".to_owned()
        } else {
            format!("all {excluded} discovered homes are excluded from --auto")
        };
        format!(
            "No eligible {name} home for --auto ({scope}); inspect `jig {command} homes` or pass HOME explicitly"
        )
    } else if excluded > 0 {
        let count = if excluded == 1 {
            "1 home excluded from --auto".to_owned()
        } else {
            format!("{excluded} homes excluded from --auto")
        };
        format!(
            "No eligible {name} home with fresh subscription headroom ({count}); inspect `jig {command} homes --usage` or pass HOME explicitly"
        )
    } else {
        format!(
            "No eligible {name} home with fresh subscription headroom; inspect `jig {command} homes --usage` or pass HOME explicitly"
        )
    };
    if let Some(attempts) = report["inspection_attempts"].as_u64()
        && attempts > 1
    {
        message.push_str(&format!(". Jig made {attempts} inspection attempts because some usage readings were unavailable."));
    }
    message
}

pub(super) fn format_human_no_eligible_home(message: &str, report: &Value) -> String {
    let warnings = report["warnings"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if warnings.is_empty() {
        return message.to_owned();
    }
    let mut lines = vec![message.to_owned()];
    for warning in warnings {
        if let Some(text) = warning.as_str() {
            lines.push(format!("Warning: {}", jig_tui::sanitize_text(text)));
        }
    }
    lines.join("\n")
}

fn summary(value: &Value) -> String {
    let selection = &value["selection"];
    let selected = selection["selected_index"].as_u64().unwrap_or_default() as usize;
    let candidate = &selection["candidates"][selected];
    let remaining = candidate["assessment"]["remaining_percent"]
        .as_f64()
        .unwrap_or_default();
    let weekly = &candidate["assessment"]["weekly"];
    let weekly = weekly["remaining_percent"]
        .as_f64()
        .zip(weekly["percentage_points_per_hour"].as_f64())
        .map(|(percent, rate)| {
            format!(
                "{} weekly remaining ({rate:.3} percentage points/hour), ",
                jig_tui::format_percent(percent)
            )
        })
        .unwrap_or_default();
    let score = candidate["score"].as_f64().unwrap_or_default();
    let recent = candidate["recent_launches"].as_u64().unwrap_or_default();
    let weight = candidate["capacity_weight"].as_f64().unwrap_or(1.0);
    let reserves = candidate["banked_resets"]
        .as_u64()
        .map(|count| format!("; banked resets: {count}"))
        .unwrap_or_default();
    format!(
        "  Auto selection: {weekly}{} remaining in the limiting window{reserves}{}\n  Score {score:.3} (capacity ×{weight}, {recent} recent launches)\n  Full selection decision: rerun with --dry-run --json",
        jig_tui::format_percent(remaining),
        if selection["partial"] == true {
            " (partial inspection)"
        } else {
            ""
        },
    )
}
