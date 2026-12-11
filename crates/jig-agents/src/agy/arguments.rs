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
    let mut possible_value = false;
    let mut modes = ResumeModes::default();
    while let Some(arg) = args.next() {
        let bytes = arg.as_encoded_bytes();
        if possible_value && !resume && (bytes == b"--" || !bytes.starts_with(b"-")) {
            // This token could be an option value or the start of a different
            // command. Keep checking routing flags in either interpretation.
            context = Context::Other;
            possible_value = false;
        }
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
        let value = parts.next();
        if matches!(name, b"gemini_dir" | b"app_data_dir")
            || ((possible_value || matches!(context, Context::Acp | Context::Other))
                && matches!(name, b"gemini-dir" | b"app-data-dir" | b"cli_dir_name"))
        {
            bail!(
                "Antigravity home-routing flags are reserved by Jig; select the profile with HOME"
            );
        }
        if resume {
            modes.observe(name, value, possible_value)?;
        }
        if value.is_some() {
            possible_value = false;
            continue;
        }
        match takes_value(context, name) {
            Some(true) if !possible_value => {
                args.next();
            }
            Some(true) => {} // The next token could still be a native option or command.
            Some(false) => possible_value = false,
            // An unrecognized flag can consume one value. A complete option
            // (a boolean or an inline value) restores an unambiguous boundary.
            None if matches!(context, Context::Global | Context::Acp) => possible_value = true,
            None => {}
        }
    }
    modes.ensure_local()
}

#[derive(Default)]
struct ResumeModes {
    remote_agent: bool,
    hub: bool,
}

impl ResumeModes {
    fn observe(&mut self, name: &[u8], value: Option<&[u8]>, possible_value: bool) -> Result<()> {
        let (active, flag) = match name {
            b"conversation" | b"resume" | b"r" | b"continue" | b"c" => bail!(
                "Antigravity conversation selectors conflict with the session ID supplied to jig agy resume"
            ),
            b"remote-agent" | b"noremote-agent" => (&mut self.remote_agent, "remote-agent"),
            b"hub" | b"nohub" => (&mut self.hub, "hub"),
            _ => return Ok(()),
        };
        let enabled = match value {
            _ if name.starts_with(b"no") => false,
            None | Some(b"true" | b"True" | b"TRUE" | b"t" | b"T" | b"1") => true,
            Some(b"false" | b"False" | b"FALSE" | b"f" | b"F" | b"0") => false,
            _ => bail!("Invalid boolean value for Antigravity --{flag}"),
        };
        // A flag that could be the preceding option's value cannot reliably
        // disable a mode that was already enabled.
        *active = enabled || (possible_value && *active);
        Ok(())
    }

    fn ensure_local(&self) -> Result<()> {
        anyhow::ensure!(
            !self.remote_agent,
            "Antigravity --remote-agent cannot resume a local conversation. Use jig agy launch for a remote session."
        );
        anyhow::ensure!(
            !self.hub,
            "Antigravity --hub cannot resume a local conversation. Use jig agy launch to start the Hub server."
        );
        Ok(())
    }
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
        Context::Global if global_boolean(name) => Some(false),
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
            | b"AuditLogPath"
            | b"effort"
            | b"hub-port"
            | b"input-format"
            | b"json-schema"
            | b"log-file"
            | b"log_backtrace_at"
            | b"log_dir"
            | b"log_link"
            | b"logbuflevel"
            | b"mlock_style"
            | b"mode"
            | b"output-format"
            | b"print-timeout"
            | b"project"
            | b"remote-control-name"
            | b"settings"
            | b"stderrthreshold"
            | b"undefok"
            | b"v"
            | b"vmodule" => Some(true),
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

// agy's global booleans (including the logging flags in --helpfull) accept
// the native "no" prefix. Neither spelling consumes the following argument.
fn global_boolean(name: &[u8]) -> bool {
    matches!(
        name.strip_prefix(b"no").unwrap_or(name),
        b"AuditLogVerbose"
            | b"alsologtostderr"
            | b"c"
            | b"continue"
            | b"dangerously-skip-permissions"
            | b"disable-slash-commands"
            | b"disable_log_to_disk"
            | b"hub"
            | b"logtostderr"
            | b"new-project"
            | b"protosanitizer_use_old_annotation_sets"
            | b"protosanitizer_use_sensitivity_based_logic"
            | b"protosanitizer_use_streamz_for_sanitization_monitoring"
            | b"remote-agent"
            | b"remote-control"
            | b"sandbox"
            | b"silent_init"
            | b"syslog_on_start"
            | b"use_local_chrome"
            | b"util_status_save_stack_trace"
            | b"version"
    )
}
