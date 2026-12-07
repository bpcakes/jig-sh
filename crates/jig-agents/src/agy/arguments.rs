use std::ffi::OsString;

use anyhow::{Result, bail};

#[derive(Clone, Copy, PartialEq)]
enum Context {
    Global,
    Acp,
    Mcp,
    McpAdd,
    McpCommand,
    Other,
}

fn subcommand(name: &[u8]) -> Context {
    match name {
        b"acp" => Context::Acp,
        b"mcp" => Context::Mcp,
        _ => Context::Other,
    }
}

/// Validate forwarded arguments before selecting a launch profile.
pub fn validate_launch_args(args: &[OsString]) -> Result<()> {
    validate(args, false)
}

/// Validate the caller's arguments before adding Jig's own conversation selector.
pub fn validate_resume_args(args: &[OsString]) -> Result<()> {
    validate(args, true)
}

fn validate(args: &[OsString], resume: bool) -> Result<()> {
    let mut args = args.iter();
    let mut context = Context::Global;
    while let Some(arg) = args.next() {
        let bytes = arg.as_encoded_bytes();
        if bytes == b"--" {
            match context {
                Context::Global => {
                    // agy can still dispatch a subcommand after its global terminator.
                    let Some(command) = args.next() else { break };
                    reject_resume_subcommand(resume)?;
                    let command = command.as_encoded_bytes();
                    if command.starts_with(b"-") {
                        break;
                    }
                    context = subcommand(command);
                    continue;
                }
                Context::Acp | Context::McpAdd | Context::McpCommand => break,
                _ => {}
            }
        }
        let Some(option) = bytes
            .strip_prefix(b"--")
            .or_else(|| bytes.strip_prefix(b"-"))
        else {
            reject_resume_subcommand(resume)?;
            context = match context {
                Context::Global => subcommand(bytes),
                Context::Mcp if bytes == b"add" => Context::McpAdd,
                Context::McpAdd => Context::McpCommand, // server name
                Context::McpCommand => break,           // executable and its remaining arguments
                _ => Context::Other,
            };
            continue;
        };
        let mut parts = option.splitn(2, |&b| b == b'=');
        let name = parts.next().unwrap_or_default();
        if matches!(name, b"gemini_dir" | b"app_data_dir")
            || (matches!(context, Context::Acp | Context::Other)
                && matches!(name, b"gemini-dir" | b"app-data-dir" | b"cli_dir_name"))
        {
            bail!(
                "Antigravity home-routing flags are reserved by Jig; select the profile with HOME"
            );
        }
        if resume
            && matches!(context, Context::Global | Context::Other)
            && matches!(
                name,
                b"conversation" | b"resume" | b"r" | b"continue" | b"c"
            )
        {
            bail!(
                "Antigravity conversation selectors conflict with the session ID supplied to jig agy resume"
            );
        }
        if parts.next().is_some() {
            continue;
        }
        match takes_value(context, name) {
            Some(true) => {
                args.next();
            }
            Some(false) => {}
            None if matches!(context, Context::Global | Context::Acp) => {
                // Unknown arity: keep protecting routing tokens, without assuming
                // a later argument is an option value or a subcommand delimiter.
                context = Context::Other;
            }
            None => {}
        }
    }
    Ok(())
}

// A root agy session has no positional arguments. Its first unconsumed
// positional token dispatches a subcommand even after the global terminator.
fn reject_resume_subcommand(resume: bool) -> Result<()> {
    anyhow::ensure!(
        !resume,
        "Native Antigravity subcommands cannot resume the session ID supplied to jig agy resume"
    );
    Ok(())
}

// Known native value options can consume a literal flag or even "--". An
// inline value was already handled by the caller and consumes no extra argv.
fn takes_value(context: Context, name: &[u8]) -> Option<bool> {
    match context {
        Context::Global => match name {
            b"p"
            | b"print"
            | b"prompt"
            | b"i"
            | b"prompt-interactive"
            | b"r"
            | b"conversation"
            | b"resume"
            | b"model"
            | b"agent"
            | b"add-dir"
            | b"effort"
            | b"input-format"
            | b"json-schema"
            | b"log-file"
            | b"mode"
            | b"output-format"
            | b"print-timeout"
            | b"project"
            | b"remote-control-name"
            | b"settings" => Some(true),
            b"c"
            | b"continue"
            | b"dangerously-skip-permissions"
            | b"disable-slash-commands"
            | b"new-project"
            | b"remote-agent"
            | b"remote-control"
            | b"sandbox" => Some(false),
            _ => None,
        },
        Context::Acp => match name {
            b"add-dir"
            | b"agent"
            | b"cli_log_file"
            | b"cloud_code_endpoint"
            | b"ide-mcp-port"
            | b"ide_mcp_port"
            | b"log-file"
            | b"override_user_agent_name" => Some(true),
            b"dangerously-skip-permissions"
            | b"disable-telemetry"
            | b"disable_telemetry"
            | b"h"
            | b"help"
            | b"include-default-customizations"
            | b"is_google3_workspace"
            | b"is_google_internal"
            | b"login"
            | b"process-per-session"
            | b"sandbox"
            | b"stdio"
            | b"use_stubby_auth"
            | b"worker" => Some(false),
            _ => None,
        },
        Context::McpAdd if matches!(name, b"env" | b"e" | b"header" | b"H" | b"type" | b"t") => {
            Some(true)
        }
        _ => None,
    }
}
