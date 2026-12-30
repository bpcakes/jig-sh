use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::Result;
use clap::Subcommand;
use jig_agents::agy::Agy;

use super::agent_run;
mod render;

#[derive(Debug, Subcommand)]
pub(crate) enum AgyCommand {
    /// List the native Antigravity home and alternate profiles.
    Homes {
        /// Inspect each profile with agy usage --json (agy 1.5.22 or later).
        #[arg(long)]
        usage: bool,
    },
    /// Launch Antigravity in the selected home, or open the searchable home picker.
    #[command(
        after_help = "The default home uses Antigravity's native login. A name selects an existing\n~/.gemini-NAME or ~/.config/agy-profiles/NAME with its own file login.\nUse ./NAME for a relative path. Arguments after -- are passed to agy verbatim.\n\nExamples:\n  jig agy launch work\n  jig agy launch --auto --dry-run --json\n  jig agy launch work -- -p \"Review the changes\""
    )]
    Launch {
        /// Profile name or path. Omit for the interactive picker.
        #[arg(value_name = "HOME")]
        home: Option<PathBuf>,
        /// Balance weekly and five-hour quota per hour across recent launches.
        #[arg(long = "auto", conflicts_with = "home")]
        auto_select: bool,
        /// Preview the prepared command. Combine with --json for structured output.
        #[arg(long)]
        dry_run: bool,
        #[arg(last = true, allow_hyphen_values = true, value_name = "AGY_ARGS")]
        args: Vec<OsString>,
    },
    /// Find a local conversation by UUID and resume it in its owning home.
    Resume {
        #[arg(value_name = "SESSION_ID")]
        session: String,
        /// Select the home directly and skip conversation lookup.
        #[arg(long, value_name = "HOME")]
        home: Option<PathBuf>,
        /// Preview the resolved command.
        #[arg(long)]
        dry_run: bool,
        #[arg(last = true, allow_hyphen_values = true, value_name = "AGY_ARGS")]
        args: Vec<OsString>,
    },
}

pub(super) fn run(command: AgyCommand, json: bool) -> Result<()> {
    match command {
        AgyCommand::Homes { usage } => agent_run::homes(&Agy, usage, json, render::homes),
        AgyCommand::Launch {
            home,
            auto_select,
            dry_run,
            args,
        } => {
            jig_agents::agy::validate_launch_args(&args)?;
            agent_run::launch(
                &Agy,
                home.as_deref(),
                &args,
                auto_select,
                dry_run,
                json,
                render::command,
            )
        }
        AgyCommand::Resume {
            session,
            home,
            dry_run,
            args,
        } => agent_run::resume(
            &Agy,
            &session,
            home.as_deref(),
            args,
            dry_run,
            json,
            render::command,
        ),
    }
}

impl agent_run::ResumeProvider for Agy {
    const COMMAND: &'static str = "agy resume";
    const SELECTOR: &'static str = "--conversation";
    const SEARCHING: &'static str = "find the Antigravity home containing the conversation";
    const FOUND: &'static str = "found the conversation's home";
    const START_FAILURE: &'static str = super::home_picker::START_FAILURE;
    const RETIREMENT_FAILURE: &'static str = super::home_picker::RETIREMENT_FAILURE;

    fn validate_session(session: &str, args: &[OsString]) -> Result<String> {
        let session = jig_agents::agy::normalize_session_id(session)?;
        jig_agents::agy::validate_resume_args(args)?;
        Ok(session)
    }
}
