//! Resolve a session home and prepare native arguments before the usual launch handoff.

use std::ffi::OsString;
use std::path::Path;

use anyhow::Result;
use jig_agents::agent_provider::SessionProvider;
use jig_execution::progress::CliProgress;

use super::{Render, finish, validate_output};

/// Provider-specific CLI syntax and lookup messages. Home identity and
/// lookup semantics stay with the provider's SessionProvider implementation.
pub(in crate::cli) trait ResumeProvider: SessionProvider {
    const COMMAND: &'static str;
    const SELECTOR: &'static str;
    const SEARCHING: &'static str;
    const FOUND: &'static str;
    const START_FAILURE: &'static str;
    const RETIREMENT_FAILURE: &'static str;

    fn validate_session(session: &str, args: &[OsString]) -> Result<String>;
}

pub(in crate::cli) fn resume<P: ResumeProvider>(
    provider: &P,
    session: &str,
    home: Option<&Path>,
    forwarded: Vec<OsString>,
    dry_run: bool,
    json: bool,
    output: Render,
) -> Result<()> {
    validate_output::<P>("resume", dry_run, json)?;
    let session = P::validate_session(session, &forwarded)?;
    let home = match home {
        Some(path) => provider.resolve(path)?,
        None => lookup(provider, &session, json)?,
    };
    let args = native_args::<P>(session, forwarded);
    let mut prepared = provider.prepare(&home, &args)?;
    // Retain the exact argv, executable and home mode the provider prepared.
    prepared.report["command"] = P::COMMAND.into();
    finish::<P>(prepared, dry_run, json, output)
}

fn native_args<P: ResumeProvider>(session: String, forwarded: Vec<OsString>) -> Vec<OsString> {
    let mut args = Vec::with_capacity(2 + forwarded.len());
    args.push(P::SELECTOR.into());
    args.push(session.into());
    args.extend(forwarded);
    args
}

fn lookup<P: ResumeProvider>(provider: &P, session: &str, json: bool) -> Result<P::Home> {
    let progress = if json {
        CliProgress::disabled(P::COMMAND)
    } else {
        CliProgress::new(P::COMMAND)
    };
    progress.header(P::SEARCHING);
    let result = crate::signal_supervision::supervise(
        P::START_FAILURE,
        P::RETIREMENT_FAILURE,
        |cancelled| {
            provider.resolve_session(session, &cancelled, &mut |done, total| {
                progress.step("inspect homes", format!("{done}/{total}"));
            })
        },
    );
    let home = progress.log_blocked_on_err(result)?;
    progress.done(P::FOUND);
    Ok(home)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use jig_agents::agy::Agy;
    use jig_agents::claude::provider::Claude;
    use jig_agents::codex::provider::Codex;

    use super::{ResumeProvider, native_args};

    #[test]
    fn resume_arguments_keep_the_normalized_id_before_forwarded_arguments() {
        fn check<P: ResumeProvider>(selector: &str, flag: &str) {
            let session = "019FE6E4-972F-7392-AAF3-58CB652A4E20";
            let forwarded = vec![flag.into(), "prompt with spaces".into()];
            let normalized = P::validate_session(session, &forwarded).unwrap();
            assert_eq!(
                native_args::<P>(normalized, forwarded),
                [
                    selector,
                    "019fe6e4-972f-7392-aaf3-58cb652a4e20",
                    flag,
                    "prompt with spaces",
                ]
                .map(OsString::from)
            );
        }
        check::<Claude>("--resume", "--model");
        check::<Codex>("resume", "--search");
        check::<Agy>("--conversation", "-p");
    }
}
