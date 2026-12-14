use jig_context::RepoContext;

use super::answers::RenderAnswers;

pub(super) const fn jig_launcher(minimal_footprint: bool) -> &'static str {
    if minimal_footprint {
        "jig"
    } else {
        "scripts/jig"
    }
}

pub(super) fn generated_gates(ctx: &RepoContext, answers: &RenderAnswers) -> Vec<String> {
    let launcher = jig_launcher(answers.is_minimal_footprint());
    if ctx.contract_version() < 6 {
        return vec![format!("{launcher} check")];
    }
    let mut gates = Vec::new();
    if answers.bootstrap_command_configured() {
        gates.push(format!("{launcher} bootstrap"));
    }
    gates.push(format!("{launcher} check contract"));
    if answers.go_backend_enabled() {
        gates.extend([
            format!("{launcher} check fmt"),
            format!("{launcher} check lint"),
            format!("{launcher} check test"),
        ]);
    } else {
        gates.extend([
            format!("{launcher} check fmt"),
            format!("{launcher} check clippy"),
            format!("{launcher} check test"),
        ]);
    }
    if ctx
        .action_specs()
        .iter()
        .any(|action| action.target.to_string() == "repo:file-budget")
    {
        gates.push(format!("{launcher} check repo:file-budget"));
    }
    if answers.sqlx_enabled() {
        gates.push(format!("{launcher} check sqlx"));
    }
    if answers.schema_dump_enabled() {
        gates.push(format!("{launcher} check schema"));
    }
    if answers.frontend_harness_enabled() {
        gates.extend([
            format!("{launcher} check typescript-lint"),
            format!("{launcher} check typescript-typecheck"),
            format!("{launcher} check typescript-build"),
            format!("{launcher} check typescript-coverage"),
        ]);
    }
    gates
}
