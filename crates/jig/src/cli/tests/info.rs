use super::super::*;
use clap::Parser;

#[test]
fn parses_top_level_info_command_and_explain_alias() {
    let cli = Cli::try_parse_from(["jig", "info"]).unwrap();

    match cli.command {
        CommandKind::Info(opts) => {
            assert!(!opts.commands);
            assert_eq!(
                opts.projection,
                jig_repository::surface::ResponseSurface::Standard
            );
        }
        other => panic!("expected info command, got {other:?}"),
    }

    let with_json = Cli::try_parse_from(["jig", "info", "--json"]).unwrap();
    assert!(with_json.json);
    match with_json.command {
        CommandKind::Info(opts) => assert!(!opts.commands),
        other => panic!("expected info command, got {other:?}"),
    }

    let alias = Cli::try_parse_from(["jig", "explain", "--json"]).unwrap();
    assert!(alias.json);
    match alias.command {
        CommandKind::Info(opts) => assert!(!opts.commands),
        other => panic!("expected info alias command, got {other:?}"),
    }

    let commands = Cli::try_parse_from(["jig", "info", "--commands"]).unwrap();
    match commands.command {
        CommandKind::Info(opts) => assert!(opts.commands),
        other => panic!("expected info commands view, got {other:?}"),
    }

    let go_version = Cli::try_parse_from(["jig", "info", "go-version"]).unwrap();
    assert!(matches!(
        go_version.command,
        CommandKind::Info(InfoOpts {
            subject: Some(InfoCommand::GoVersion),
            ..
        })
    ));

    let rejected = Cli::try_parse_from(["jig", "info", "--summary"]);
    assert!(rejected.is_err());

    for subject in ["inputs", "freshness"] {
        let error = Cli::try_parse_from(["jig", "info", subject]).unwrap_err();
        assert_eq!(error.kind(), clap::error::ErrorKind::InvalidSubcommand);
    }
}

#[test]
fn parses_explicit_agent_surfaces_and_rejects_unknown_values() {
    let info = Cli::try_parse_from([
        "jig",
        "info",
        "target",
        "api:test",
        "--projection",
        "agent-v1",
    ])
    .unwrap();
    let CommandKind::Info(opts) = info.command else {
        panic!("expected info command")
    };
    assert_eq!(
        opts.projection,
        jig_repository::surface::ResponseSurface::AgentV1
    );
    opts.validate_projection().unwrap();

    assert!(
        Cli::try_parse_from(["jig", "info", "--projection", "future"])
            .unwrap_err()
            .to_string()
            .contains("invalid value 'future'")
    );
}

#[test]
fn agent_projection_rejects_info_views_without_target_records() {
    for argv in [
        vec!["jig", "info", "--projection", "agent-v1"],
        vec!["jig", "info", "--commands", "--projection", "agent-v1"],
        vec!["jig", "info", "components", "--projection", "agent-v1"],
        vec!["jig", "info", "profiles", "--projection", "agent-v1"],
        vec![
            "jig",
            "info",
            "profile",
            "verify",
            "--projection",
            "agent-v1",
        ],
        vec!["jig", "info", "go-version", "--projection", "agent-v1"],
    ] {
        let cli = Cli::try_parse_from(argv).unwrap();
        let CommandKind::Info(opts) = cli.command else {
            panic!("expected info command")
        };
        assert_eq!(
            opts.validate_projection().unwrap_err().to_string(),
            "--projection agent-v1 requires a target-bearing info subject: workspace, component, targets, or target"
        );
    }
}
