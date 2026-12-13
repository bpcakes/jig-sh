use std::ffi::OsString;

use anyhow::{Result, bail};
use jig_agents::agent_provider::AgentProvider;
use serde_json::{Value, json};

use super::super::output::{Render, emit};

pub(super) fn launch<P: AgentProvider>(
    provider: &P,
    args: &[OsString],
    dry_run: bool,
    json_output: bool,
    output: Render,
) -> Result<()> {
    let selection = crate::signal_supervision::supervise(
        "Automatic home selection could not start signal supervision",
        "Automatic home selection signal supervision could not retire safely",
        |cancelled| jig_agents::selection::select(provider, &cancelled),
    )?;
    let Some(home) = selection.home else {
        if !json_output
            && selection.report["candidates"]
                .as_array()
                .is_some_and(Vec::is_empty)
        {
            let warnings = selection.report["warnings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str);
            return Err(super::no_homes_error::<P>(warnings));
        }
        let message = no_eligible_home_message::<P>(&selection.report);
        if json_output {
            emit(
                true,
                output,
                &json!({
                    "ok": false,
                    "schema_version": 1,
                    "command": format!("{} launch", P::METADATA.command),
                    "error": { "kind": "no_eligible_home", "message": message },
                    "selection": selection.report,
                    "exit_status": 1,
                }),
            )?;
            return Err(crate::exit::CliExit::reported(1, message).into());
        }
        bail!(
            "{}",
            format_human_no_eligible_home(&message, &selection.report)
        );
    };
    let mut prepared = provider.prepare(&home, args)?;
    prepared.report["selection"] = selection.report;
    if dry_run && !json_output {
        let summary = format!(
            "{}\n{}",
            output(&prepared.report),
            summary(&prepared.report)
        );
        return super::super::output::print_text(&summary);
    }
    super::finish::<P>(prepared, dry_run, json_output, output)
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
    if excluded > 0 && excluded_candidates == candidates.len() {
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
    }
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
    let reserves = candidate["banked_resets"]
        .as_u64()
        .map(|count| format!("; banked resets: {count}"))
        .unwrap_or_default();
    format!(
        "  Auto selection: {} remaining in the limiting window{reserves}{}\n  Full selection decision: rerun with --dry-run --json",
        jig_tui::format_percent(remaining),
        if selection["partial"] == true {
            " (partial inspection)"
        } else {
            ""
        },
    )
}
