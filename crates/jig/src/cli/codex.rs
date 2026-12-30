use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Args, Subcommand};

use jig_commands::tool_defs;

pub(super) mod render;
pub(super) mod run;

pub(super) const CODEX_AFTER_HELP: &str = "\
Codex homes are separate CODEX_HOME directories, each with its own account and
local state. Codex configuration profiles selected with codex --profile remain
independent layers inside the selected home.

Examples:
  jig codex homes
  jig codex homes --usage
  jig codex launch
  jig codex launch codex-1 -- --search
  jig codex resume 019fe6e4-972f-7392-aaf3-58cb652a4e20";

pub(super) const CODEX_LAUNCH_AFTER_HELP: &str = "\
With no HOME or --auto, open a searchable terminal picker immediately. Account and usage
details load in the background as usage meters with at-current-pace
projections; ◆ marks the best projected outcome (most headroom or least overrun).
Arrows or j/k move, / searches, r refreshes usage, Enter launches, and Esc or q cancels.
Click a home to select it, double-click to launch it, and scroll with the wheel.
A bare name such as work resolves as ~/.codex-work; use ./work to select a relative directory.
The aliases codex and default both select ~/.codex.
Arguments after -- are forwarded to Codex without shell parsing.
Use --auto to balance weekly and five-hour quota across recent launches.
All reported windows must have quota left. Inspection has a 10-second cooperative deadline.
Unknown or exhausted usage is ineligible. If no home is eligible, launch fails.
--auto --dry-run --json explains the selection (and still inspects usage).
Use automatic selection for new sessions; resume and account setup need a fixed home.

Examples:
  jig codex launch
  jig codex launch codex-1
  jig codex launch --auto -- exec --json \"Review the changes\"
  jig codex launch ~/.codex-work -- --profile deep-review
  jig codex launch codex-1 --dry-run -- --search";

pub(super) const CODEX_RESUME_AFTER_HELP: &str = "\
Jig queries every discovered Codex home for SESSION_ID, then launches Codex with
the single matching directory as CODEX_HOME. Use --home to select an explicit
home without automatic lookup. Interactive terminals show lookup progress.
Arguments after -- are forwarded to `codex resume` without shell parsing.

Examples:
  jig codex resume 019fe6e4-972f-7392-aaf3-58cb652a4e20
  jig codex resume 019fe6e4-972f-7392-aaf3-58cb652a4e20 -- --search
  jig codex resume 019fe6e4-972f-7392-aaf3-58cb652a4e20 --home codex-ac
  jig codex resume 019fe6e4-972f-7392-aaf3-58cb652a4e20 --dry-run -- --search";

#[derive(Debug, Subcommand)]
pub(crate) enum CodexCommand {
    /// List discovered Codex homes and their authenticated accounts.
    #[command(name = tool_defs::cli_command::CODEX_HOMES)]
    Homes(CodexHomesOpts),
    /// Select a Codex home and launch the Codex CLI.
    #[command(
        name = tool_defs::cli_command::CODEX_LAUNCH,
        after_help = CODEX_LAUNCH_AFTER_HELP
    )]
    Launch(CodexLaunchOpts),
    /// Find the Codex home containing a session and resume it.
    #[command(
        name = tool_defs::cli_command::CODEX_RESUME,
        after_help = CODEX_RESUME_AFTER_HELP
    )]
    Resume(CodexResumeOpts),
}

#[derive(Args, Debug)]
pub(crate) struct CodexHomesOpts {
    #[arg(
        long,
        help = "Also fetch current rate-limit windows for every discovered home"
    )]
    pub(crate) usage: bool,
}

#[derive(Args, Debug)]
pub(crate) struct CodexLaunchOpts {
    #[arg(
        value_name = "HOME",
        help = "Codex home name or path; omit to choose interactively"
    )]
    pub(crate) home: Option<PathBuf>,
    /// Balance weekly and five-hour quota per hour across recent launches.
    #[arg(long = "auto", conflicts_with = "home")]
    pub(crate) auto_select: bool,
    #[arg(
        long,
        help = "Print the selected home and Codex command without launching"
    )]
    pub(crate) dry_run: bool,
    #[arg(
        last = true,
        allow_hyphen_values = true,
        value_name = "CODEX_ARGS",
        help = "Arguments forwarded exactly to Codex after --"
    )]
    pub(crate) codex_args: Vec<OsString>,
}

#[derive(Args, Debug)]
pub(crate) struct CodexResumeOpts {
    #[arg(value_name = "SESSION_ID", help = "Codex session UUID to resume")]
    pub(crate) session_id: String,
    #[arg(
        long,
        value_name = "HOME",
        help = "Use this Codex home instead of looking up the session"
    )]
    pub(crate) home: Option<PathBuf>,
    #[arg(
        long,
        help = "Print the resolved home and Codex command without launching"
    )]
    pub(crate) dry_run: bool,
    #[arg(
        last = true,
        allow_hyphen_values = true,
        value_name = "CODEX_ARGS",
        help = "Arguments forwarded exactly to `codex resume` after --"
    )]
    pub(crate) codex_args: Vec<OsString>,
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::Path;

    use clap::Parser;

    use super::CodexCommand;
    use crate::cli::{Cli, CommandKind};

    #[test]
    fn parses_codex_homes_and_launch_commands() {
        let homes = Cli::try_parse_from(["jig", "codex", "homes", "--usage", "--json"]).unwrap();
        assert!(homes.json);
        match homes.command {
            CommandKind::Codex(CodexCommand::Homes(opts)) => assert!(opts.usage),
            other => panic!("expected codex homes command, got {other:?}"),
        }

        let launch = Cli::try_parse_from([
            "jig",
            "codex",
            "launch",
            "codex-1",
            "--dry-run",
            "--",
            "--search",
            "-c",
            "model_reasoning_effort=high",
        ])
        .unwrap();
        match launch.command {
            CommandKind::Codex(CodexCommand::Launch(opts)) => {
                assert_eq!(opts.home.as_deref(), Some(Path::new("codex-1")));
                assert!(opts.dry_run);
                assert_eq!(
                    opts.codex_args,
                    ["--search", "-c", "model_reasoning_effort=high"]
                        .into_iter()
                        .map(OsString::from)
                        .collect::<Vec<_>>()
                );
            }
            other => panic!("expected codex launch command, got {other:?}"),
        }

        let resume = Cli::try_parse_from([
            "jig",
            "codex",
            "resume",
            "019fe6e4-972f-7392-aaf3-58cb652a4e20",
            "--home",
            "codex-ac",
            "--dry-run",
            "--",
            "--search",
        ])
        .unwrap();
        match resume.command {
            CommandKind::Codex(CodexCommand::Resume(opts)) => {
                assert_eq!(opts.session_id, "019fe6e4-972f-7392-aaf3-58cb652a4e20");
                assert_eq!(opts.home.as_deref(), Some(Path::new("codex-ac")));
                assert!(opts.dry_run);
                assert_eq!(opts.codex_args, [OsString::from("--search")]);
            }
            other => panic!("expected codex resume command, got {other:?}"),
        }

        assert!(
            Cli::try_parse_from(["jig", "codex", "launch", "codex-1", "--search"]).is_err(),
            "Codex arguments must be separated from Jig arguments with --"
        );
    }
}
