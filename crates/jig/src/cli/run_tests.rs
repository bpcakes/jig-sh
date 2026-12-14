use std::ffi::OsString;

use super::argument_parsing::{args_request_json, usage_hint};
use super::*;
use crate::cli::bootstrap_hints::TEMPLATE_ERROR_HINT;
#[cfg(feature = "dev-proxy")]
use crate::cli::proxy::run::dev_launch_identity_present;
use crate::cli::runtime_dispatch::FailurePolicy;
use crate::cli::structured_error::{require_foreground_status, require_json_ok};
use crate::cli::{DevLaunchOpts, DevOpts, DevStatusOpts, DevStopOpts, DevSubcommand, InfoOpts};
use clap::Parser;

/// Parses `args` as the CLI would and returns the hint for the usage error.
fn usage_hint_for(args: &[&str]) -> Option<String> {
    let args = args.iter().map(OsString::from).collect::<Vec<_>>();
    let error = Cli::try_parse_from(&args).unwrap_err();
    usage_hint(&error, &args)
}

#[test]
fn real_agent_commands_reject_json_before_validation_or_home_lookup() {
    for provider in ["agy", "claude", "codex"] {
        for (action, input) in [("launch", "./missing-home"), ("resume", "not-a-session-id")] {
            let cli = Cli::try_parse_from(["jig", "--json", provider, action, input]).unwrap();
            let error = run_command(cli).unwrap_err();
            assert_eq!(
                error.to_string(),
                format!(
                    "--json can be used with `jig {provider} {action}` only when --dry-run is present"
                )
            );
        }
    }
}

#[test]
fn template_errors_get_hint() {
    let missing_template_value =
        Cli::try_parse_from(["jig", "adopt", ".", "--template"]).unwrap_err();
    assert_eq!(
        missing_template_value.kind(),
        clap::error::ErrorKind::InvalidValue
    );
    assert_eq!(
        usage_hint_for(&["jig", "adopt", ".", "--template"]).as_deref(),
        Some(TEMPLATE_ERROR_HINT)
    );

    assert!(usage_hint_for(&["jig", "proxy", "run", "web", "vite"]).is_none());
}

#[test]
fn missing_init_path_gets_actionable_hint() {
    let hint = usage_hint_for(&["jig", "init"]).unwrap();

    assert!(hint.contains("jig init /path/to/new-repo"));
    assert!(hint.contains(
        "--preset harness-only --repo-name new-repo --sqlx-enabled false --no-input --no-vault"
    ));
    assert!(hint.contains("--preset rust-react"));
    assert!(hint.contains("jig adopt ."));
    assert!(hint.contains("jig adopt . --write"));
    assert_eq!(
        usage_hint_for(&["jig", "--json", "init", "--preset", "harness-only"]),
        Some(hint)
    );
}

#[test]
fn missing_init_path_hint_examples_parse() {
    Cli::try_parse_from([
        "jig",
        "init",
        "/path/to/new-repo",
        "--preset",
        "harness-only",
        "--repo-name",
        "new-repo",
        "--sqlx-enabled",
        "false",
        "--no-input",
        "--no-vault",
    ])
    .unwrap();
    Cli::try_parse_from([
        "jig",
        "init",
        "/path/to/new-repo",
        "--preset",
        "rust-react",
        "--db",
        "postgres",
        "--frontends",
        "web,landing,admin",
    ])
    .unwrap();
    Cli::try_parse_from(["jig", "adopt", "."]).unwrap();
    Cli::try_parse_from(["jig", "adopt", ".", "--write"]).unwrap();
}

#[test]
fn unrelated_parse_errors_do_not_get_missing_init_path_hint() {
    let missing_proxy_args = Cli::try_parse_from(["jig", "proxy", "run"]).unwrap_err();
    assert_eq!(
        missing_proxy_args.kind(),
        clap::error::ErrorKind::MissingRequiredArgument
    );
    assert!(usage_hint_for(&["jig", "proxy", "run"]).is_none());
    assert!(usage_hint_for(&["jig", "not-a-command"]).is_none());
}

#[test]
fn ok_false_fails_only_the_commands_whose_result_is_an_outcome() {
    let error = require_json_ok(true, &serde_json::json!({ "ok": false }))
        .unwrap_err()
        .to_string();
    assert!(error.contains("ok=false"));
    require_json_ok(false, &serde_json::json!({ "ok": false })).unwrap();

    let failure = |args: &[&str]| match Cli::try_parse_from(args).unwrap().command {
        CommandKind::Agent(command) => command.into_dispatch().failure,
        CommandKind::State(command) => command.into_dispatch().failure,
        CommandKind::Check(opts) => opts.into_dispatch().unwrap().failure,
        CommandKind::Run(opts) => opts.into_dispatch().unwrap().failure,
        other => panic!("{other:?} does not dispatch through the runtime"),
    };
    for args in [
        &["jig", "agent", "doctor"][..],
        &["jig", "check", "test"][..],
        &["jig", "run", "api:test"][..],
    ] {
        assert_eq!(failure(args), FailurePolicy::OkFalseFails, "{args:?}");
    }
    // Reports stay inspectable: their JSON may carry `ok: false` without
    // turning the report into a CLI error.
    for args in [
        &["jig", "agent", "bootstrap"][..],
        &["jig", "state", "summary"][..],
    ] {
        assert_eq!(failure(args), FailurePolicy::ErrorsOnly, "{args:?}");
    }
}

mod child_exit;
mod runtime_pin;
