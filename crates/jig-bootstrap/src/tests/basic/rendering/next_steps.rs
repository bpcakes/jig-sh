use super::*;

fn copy_result(bootstrap: bool, dry_run: bool, minimal: bool) -> initial_copy::BootstrapCopyResult {
    initial_copy::BootstrapCopyResult {
        default_branch: Some("main".into()),
        bootstrap_command_configured: bootstrap,
        frontend_apps_configured: bootstrap,
        dev_apps_configured: bootstrap,
        file_budget_audit_available: !minimal,
        sqlx_enabled: bootstrap,
        schema_dump_enabled: bootstrap,
        minimal_footprint: minimal,
        full_to_minimal_transition: false,
        render_preview: initial_copy::AdoptionRenderPreview::default(),
        apply_report: sync::ApplyRenderReport {
            dry_run,
            ..sync::ApplyRenderReport::default()
        },
        notes: Vec::new(),
    }
}

#[test]
fn adopted_full_harness_next_steps_cover_configured_capabilities() {
    let result = copy_result(true, false, false);
    let steps = initial_next_steps(
        InitialCommand::Adopt,
        Path::new("/tmp/demo"),
        &result,
        false,
    );
    assert_eq!(steps[0], "cd /tmp/demo");
    for expected in [
        "scripts/jig doctor",
        "scripts/jig bootstrap",
        "scripts/jig check contract",
        "scripts/jig info targets",
        "scripts/jig dev",
    ] {
        assert!(steps.iter().any(|step| step == expected));
    }
    for expected in [
        "scripts/jig check sqlx",
        "scripts/dump-schema.sh",
        "Commit the adoption diff",
    ] {
        assert!(steps.iter().any(|step| step.contains(expected)));
    }
    assert!(!steps.iter().any(|step| step.starts_with("Review ")));

    let commands = initial_command_report(&result);
    assert!(
        commands
            .iter()
            .all(|command| !command.contains("run jig ") && !command.contains("through jig "))
    );
    assert!(
        commands
            .iter()
            .all(|command| command.contains("scripts/jig"))
    );
}

#[test]
fn preview_next_steps_do_not_run_generated_commands() {
    let steps = initial_next_steps(
        InitialCommand::Adopt,
        Path::new("/tmp/preview"),
        &copy_result(true, true, false),
        false,
    );
    assert!(
        steps
            .iter()
            .any(|step| step.contains("jig adopt . --write"))
    );
    assert!(
        steps
            .iter()
            .any(|step| step == "No files were changed by this preview.")
    );
    assert!(!steps.iter().any(|step| step.starts_with("scripts/jig")));
}

#[test]
fn init_next_steps_quote_destinations_with_spaces() {
    let steps = initial_next_steps(
        InitialCommand::Init,
        Path::new("/tmp/demo repo"),
        &copy_result(false, false, false),
        false,
    );
    assert_eq!(steps[0], "cd '/tmp/demo repo'");
}

#[test]
fn init_without_bootstrap_skips_dependency_installation() {
    let result = copy_result(false, false, false);
    let steps = initial_next_steps(
        InitialCommand::Init,
        Path::new("/tmp/no-bootstrap"),
        &result,
        false,
    );
    assert!(!steps.iter().any(|step| step == "scripts/jig bootstrap"));
    assert!(
        steps
            .iter()
            .any(|step| step == "scripts/jig check contract")
    );
    let commands = initial_command_report(&copy_result(false, false, true));
    assert_eq!(
        commands[0],
        "bootstrap_command not configured; skip jig bootstrap"
    );
    assert!(
        commands
            .iter()
            .all(|command| !command.contains("scripts/jig"))
    );
}
