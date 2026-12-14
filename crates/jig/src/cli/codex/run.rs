use std::ffi::OsString;

use anyhow::Result;
use jig_agents::codex::provider::Codex;

use super::{CodexCommand, CodexLaunchOpts, CodexResumeOpts, render};
use crate::cli::agent_run;

pub(in crate::cli) fn run_codex_command(command: CodexCommand, json_output: bool) -> Result<()> {
    match command {
        CodexCommand::Homes(opts) => agent_run::homes(
            &Codex,
            opts.usage,
            json_output,
            render::format_codex_homes_summary,
        ),
        CodexCommand::Launch(opts) => run_codex_launch(opts, json_output),
        CodexCommand::Resume(opts) => run_codex_resume(opts, json_output),
    }
}

impl agent_run::ResumeProvider for Codex {
    const COMMAND: &'static str = "codex resume";
    const SELECTOR: &'static str = "resume";
    const SEARCHING: &'static str = "find the Codex home containing the session";
    const FOUND: &'static str = "found the session's Codex home";
    const START_FAILURE: &'static str = "Codex session lookup was not started because the process-wide signal session is unavailable";
    const RETIREMENT_FAILURE: &'static str =
        "Codex session lookup signal supervision could not retire safely";

    fn validate_session(session: &str, _args: &[OsString]) -> Result<String> {
        jig_agents::codex::normalize_session_id(session)
    }
}

fn run_codex_resume(opts: CodexResumeOpts, json_output: bool) -> Result<()> {
    agent_run::resume(
        &Codex,
        &opts.session_id,
        opts.home.as_deref(),
        opts.codex_args,
        opts.dry_run,
        json_output,
        render::format_codex_resume_summary,
    )
}

fn run_codex_launch(opts: CodexLaunchOpts, json_output: bool) -> Result<()> {
    agent_run::launch(
        &Codex,
        opts.home.as_deref(),
        &opts.codex_args,
        opts.auto_select,
        opts.dry_run,
        json_output,
        render::format_codex_launch_summary,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use jig_agents::agent_provider::AgentProvider;
    use std::path::PathBuf;

    #[test]
    fn real_launch_rejects_json_before_resolving_or_starting_codex() {
        let error = run_codex_launch(
            CodexLaunchOpts {
                home: Some(PathBuf::from("does-not-need-to-exist")),
                auto_select: false,
                dry_run: false,
                codex_args: Vec::new(),
            },
            true,
        )
        .unwrap_err();

        assert!(error.to_string().contains("only when --dry-run is present"));
    }

    #[test]
    fn real_resume_rejects_json_before_validating_or_resolving() {
        let error = run_codex_resume(
            CodexResumeOpts {
                session_id: "not-a-session-id".into(),
                home: Some(PathBuf::from("does-not-need-to-exist")),
                dry_run: false,
                codex_args: Vec::new(),
            },
            true,
        )
        .unwrap_err();

        assert!(error.to_string().contains("only when --dry-run is present"));
    }

    #[test]
    fn picker_home_is_revalidated_after_inspection() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join(".codex-work");
        std::fs::create_dir(&home).unwrap();

        assert_eq!(
            Codex.revalidate(&home).unwrap(),
            home.canonicalize().unwrap()
        );
        std::fs::remove_dir(&home).unwrap();
        assert!(Codex.revalidate(&home).is_err());
    }
}
