use anyhow::Result;
use jig_context::RepoContext;

use super::StatusCommand;
use super::render;
use crate::cli::output::emit;

pub(in crate::cli) fn run_status_command(command: StatusCommand, json_output: bool) -> Result<()> {
    let StatusCommand::Run { run_id } = command;
    let ctx = RepoContext::load()?;
    let output = status_run_output(&ctx, &run_id)?;
    emit(json_output, render::format_run_status_summary, &output)
}

fn status_run_output(ctx: &RepoContext, run_id: &str) -> Result<serde_json::Value> {
    let run = jig_state::reconcile_run_for_inspection(ctx, run_id)?;
    let mut output = serde_json::to_value(run)?;
    output["ok"] = serde_json::json!(true);
    output["command"] = serde_json::json!("status run");
    Ok(output)
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;
    use crate::test_env::TestRepoBuilder;

    #[test]
    fn status_run_reconciles_an_abandoned_worker_before_rendering() {
        let temp = tempdir().unwrap();
        TestRepoBuilder::new(temp.path())
            .required_commands(["rust_test_command"])
            .write();
        let ctx = jig_context::RepoContext::load_from(temp.path()).unwrap();
        let target: jig_contract::TargetId = "repo:test".parse().unwrap();
        let plan = jig_contract::RunPlan::new(
            "run-plan_1",
            "sha256:config",
            jig_contract::SourceIdentity::new(None, "sha256:worktree"),
            vec![jig_contract::PlannedTarget::new(
                target.clone(),
                jig_contract::ActionIntent::Check,
                jig_contract::ActionRunner::command("rust_test_command"),
                "sha256:input",
            )],
            vec![vec![target]],
        );
        let (started, lease) = jig_state::start_run(&ctx, plan).unwrap();
        drop(lease);

        let output = status_run_output(&ctx, &started.result.run_id).unwrap();

        assert_eq!(output["command"], "status run");
        assert_eq!(output["result"]["status"], "completed");
        assert_eq!(output["result"]["conclusion"], "blocked");
    }
}
