use jig_tui::sanitize_text;
use serde_json::Value;

use jig_agents::agent_provider::AgentProvider;
use jig_agents::claude::provider::Claude;

use crate::cli::output::command_display::CommandDisplay;

pub(in crate::cli) fn homes_summary(value: &Value) -> String {
    let mut lines = vec!["Claude homes".to_owned()];
    if let Some(homes) = value["homes"].as_array() {
        for home in homes {
            let marker = if home["current"] == true { "*" } else { " " };
            lines.push(format!(
                "  {marker} {}  {}{}{}",
                text(&home["name"]),
                text(&home["path"]),
                if home["default_config"] == true {
                    " [default config]"
                } else {
                    ""
                },
                if home["auto_excluded"] == true {
                    " [excluded from --auto]"
                } else {
                    ""
                }
            ));
            if value["usage_included"] == true {
                if let Some(email) = home["account"]["email"].as_str() {
                    lines.push(format!("      Account: {}", sanitize_text(email)));
                }
                if let Some(plan) = home["account"]["plan_type"].as_str() {
                    lines.push(format!("      Plan: {}", sanitize_text(plan)));
                }
                if let Some(error) = home["inspection_error"]
                    .as_str()
                    .or_else(|| home["usage_error"].as_str())
                {
                    lines.push(format!("      Usage unavailable: {}", sanitize_text(error)));
                } else {
                    lines.push(format!(
                        "      {}",
                        crate::cli::output::usage::format_limits(
                            &home["rate_limits"],
                            Claude::METADATA.subscription_bucket
                        )
                    ));
                }
            }
        }
        if homes.is_empty() {
            lines.push("  No Claude homes found. Create ~/.claude or ~/.claude-NAME, then launch it with -- auth login.".into());
        } else {
            lines.push("  * = current configuration mode".into());
        }
    }
    if let Some(warnings) = value["warnings"].as_array() {
        for warning in warnings {
            lines.push(format!("Warning: {}", text(warning)));
        }
    }
    lines.join("\n")
}

pub(in crate::cli) fn launch_summary(value: &Value) -> String {
    command_summary(value, "Claude launch")
}

pub(in crate::cli) fn resume_summary(value: &Value) -> String {
    command_summary(value, "Claude resume")
}

fn command_summary(value: &Value, label: &str) -> String {
    let mut display = CommandDisplay::default();
    let args = value["args"]
        .as_array()
        .map(|args| {
            args.iter()
                .map(|arg| format!("{:?}", display.text(arg.as_str().unwrap_or_default())))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let output = format!(
        "{label} (dry run)\n  CLAUDE_CONFIG_DIR: {}\n  Executable: {}\n  Arguments (display only; not shell syntax): {args}",
        if value["config_dir"].is_null() {
            "unset (Claude default configuration)".to_owned()
        } else {
            display.text(value["config_dir"].as_str().unwrap_or_default())
        },
        display.text(value["claude_bin"].as_str().unwrap_or_default())
    );
    display.finish(output, value["representation_lossy"] == true)
}

fn text(value: &Value) -> String {
    sanitize_text(value.as_str().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{homes_summary, resume_summary};

    #[test]
    fn resume_summary_identifies_the_resume_dry_run() {
        let summary = resume_summary(&json!({
            "config_dir": "/tmp/ExampleHome/.claude-work",
            "claude_bin": "claude",
            "args": ["--resume", "2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f"]
        }));
        assert!(summary.starts_with("Claude resume (dry run)"), "{summary}");
        assert!(
            summary.contains("CLAUDE_CONFIG_DIR: /tmp/ExampleHome/.claude-work"),
            "{summary}"
        );
        assert!(
            summary.contains(r#""--resume" "2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f""#),
            "{summary}"
        );
    }

    #[test]
    fn usage_summary_names_the_signed_in_account_when_known() {
        let summary = homes_summary(&json!({
            "usage_included": true,
            "homes": [
                {"name": "claude-work", "path": "/tmp/ExampleHome/.claude-work", "current": true,
                 "account": {"type": "Claude", "email": "person\u{202e}@example.com", "plan_type": "max"},
                 "rate_limits": []},
                {"name": "claude-team", "path": "/tmp/ExampleHome/.claude-team", "current": false,
                 "account": {"type": "Claude", "email": null, "plan_type": "pro"},
                 "rate_limits": []}
            ]
        }));
        assert!(
            summary.contains("      Account: person\u{fffd}@example.com"),
            "{summary}"
        );
        assert_eq!(summary.matches("Account:").count(), 1, "{summary}");
        assert!(summary.contains("      Plan: pro"), "{summary}");
    }

    #[test]
    fn homes_summary_marks_auto_excluded_homes() {
        let summary = homes_summary(&json!({
            "homes": [
                {"name": "claude", "path": "/tmp/ExampleHome/.claude", "default_config": true, "current": true, "auto_excluded": true},
                {"name": "claude-reserved", "path": "/tmp/ExampleHome/.claude-reserved", "default_config": false, "current": false, "auto_excluded": true},
                {"name": "claude-work", "path": "/tmp/ExampleHome/.claude-work", "default_config": false, "current": false, "auto_excluded": false}
            ]
        }));
        assert!(
            summary.contains(
                "  * claude  /tmp/ExampleHome/.claude [default config] [excluded from --auto]"
            ),
            "{summary}"
        );
        assert!(
            summary.contains(
                "    claude-reserved  /tmp/ExampleHome/.claude-reserved [excluded from --auto]"
            ),
            "{summary}"
        );
        assert!(
            summary.contains("    claude-work  /tmp/ExampleHome/.claude-work\n"),
            "{summary}"
        );
    }
}
