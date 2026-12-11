use jig_agents::{agent_provider::AgentProvider, agy::Agy};
use jig_tui::sanitize_text;
use serde_json::Value;

use crate::cli::output::{command_display::CommandDisplay, usage::format_limits};

pub(super) fn homes(report: &Value) -> String {
    let mut lines = vec!["Antigravity homes".to_owned()];
    for row in report["homes"].as_array().into_iter().flatten() {
        let mode = if row["default_config"] == true {
            "native default"
        } else {
            "file login"
        };
        lines.push(format!(
            "  {}  {}  [{}]",
            text(&row["name"]),
            text(&row["path"]),
            mode
        ));
        if report["usage_included"] == true {
            let usage = if let Some(error) = row["inspection_error"].as_str() {
                format!("Usage unavailable: {}", sanitize_text(error))
            } else if row["account"].is_null() {
                text(&row["status"])
            } else {
                format_limits(&row["rate_limits"], Agy::METADATA.subscription_bucket)
            };
            lines.push(format!("      {usage}"));
        }
    }
    for warning in report["warnings"].as_array().into_iter().flatten() {
        lines.push(format!("Warning: {}", text(warning)));
    }
    lines.join("\n")
}

fn text(v: &Value) -> String {
    sanitize_text(v.as_str().unwrap_or_default())
}

pub(super) fn command(v: &Value) -> String {
    let mut display = CommandDisplay::default();
    let mode = if v["default_config"] == true {
        "native default"
    } else {
        "file login"
    };
    let args = v["args"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|arg| format!("{:?}", display.text(arg.as_str().unwrap_or_default())))
        .collect::<Vec<_>>()
        .join(" ");
    let label = text(&v["command"]);
    let output = format!(
        "{label} (dry run)\n  Home: {} ({mode})\n  Executable: {}\n  Arguments (display only): {args}",
        display.text(v["home"].as_str().unwrap_or_default()),
        display.text(v["agy_bin"].as_str().unwrap_or_default())
    );
    display.finish(output, v["representation_lossy"] == true)
}
