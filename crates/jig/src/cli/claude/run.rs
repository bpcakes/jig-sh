use std::ffi::OsString;

use anyhow::Result;
use jig_agents::claude::provider::Claude;

use super::{ClaudeCommand, render};
use crate::cli::agent_run;

pub(in crate::cli) fn run_claude_command(command: ClaudeCommand, json_output: bool) -> Result<()> {
    match command {
        ClaudeCommand::Homes(opts) => {
            agent_run::homes(&Claude, opts.usage, json_output, render::homes_summary)
        }
        ClaudeCommand::Launch(opts) => agent_run::launch(
            &Claude,
            opts.home.as_deref(),
            &opts.claude_args,
            opts.auto_select,
            opts.dry_run,
            json_output,
            render::launch_summary,
        ),
        ClaudeCommand::Resume(opts) => agent_run::resume(
            &Claude,
            &opts.session_id,
            opts.home.as_deref(),
            opts.claude_args,
            opts.dry_run,
            json_output,
            render::resume_summary,
        ),
    }
}

impl agent_run::ResumeProvider for Claude {
    const COMMAND: &'static str = "claude resume";
    const SELECTOR: &'static str = "--resume";
    const SEARCHING: &'static str = "find the Claude home containing the session";
    const FOUND: &'static str = "found the session's Claude home";
    const START_FAILURE: &'static str = "Claude session lookup was not started because the process-wide signal session is unavailable";
    const RETIREMENT_FAILURE: &'static str =
        "Claude session lookup signal supervision could not retire safely";

    fn validate_session(session: &str, _args: &[OsString]) -> Result<String> {
        jig_agents::claude::normalize_session_id(session)
    }
}
