//! Authoritative structural validation for append-only run lifecycles.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, anyhow, bail};
use jig_contract::{RunPlan, TargetId};

pub(super) fn validate_run_plan_structure(plan: &RunPlan) -> Result<()> {
    let planned_targets = plan
        .targets
        .iter()
        .map(|target| target.target.clone())
        .collect::<BTreeSet<_>>();
    if planned_targets.len() != plan.targets.len() {
        bail!("run plan contains duplicate targets");
    }

    let mut target_layers = BTreeMap::<TargetId, usize>::new();
    for (layer_index, layer) in plan.execution_layers.iter().enumerate() {
        if layer.is_empty() {
            bail!("run plan execution layer {layer_index} is empty");
        }
        for target in layer {
            if !planned_targets.contains(target) {
                bail!("run plan execution layers reference unknown target '{target}'");
            }
            if target_layers.insert(target.clone(), layer_index).is_some() {
                bail!("run plan execution layers contain duplicate target '{target}'");
            }
        }
    }

    let missing = planned_targets
        .iter()
        .filter(|target| !target_layers.contains_key(*target))
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        bail!(
            "run plan execution layers omit planned target(s): {}",
            missing.join(", ")
        );
    }

    for target in &plan.targets {
        let target_layer = target_layers[&target.target];
        for dependency in &target.depends_on {
            let dependency_layer = target_layers.get(dependency).ok_or_else(|| {
                anyhow!(
                    "run plan target '{}' depends on missing target '{dependency}'",
                    target.target
                )
            })?;
            if *dependency_layer >= target_layer {
                bail!(
                    "run plan target '{}' must execute after dependency '{dependency}'",
                    target.target
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use jig_contract::{
        ActionIntent, ActionRunner, PlannedTarget, RunPlan, SourceIdentity, TargetId,
    };

    use super::*;

    fn target(id: &str) -> TargetId {
        id.parse().unwrap()
    }

    fn plan() -> RunPlan {
        let first = target("api:prepare");
        let second = target("api:test");
        let mut second_target = PlannedTarget::new(
            second.clone(),
            ActionIntent::Check,
            ActionRunner::command("test"),
            "sha256:test-input",
        );
        second_target.depends_on.push(first.clone());
        RunPlan::new(
            "run-plan_example",
            "sha256:config",
            SourceIdentity::new(Some("abc".into()), "sha256:worktree"),
            vec![
                PlannedTarget::new(
                    first.clone(),
                    ActionIntent::Check,
                    ActionRunner::command("prepare"),
                    "sha256:prepare-input",
                ),
                second_target,
            ],
            vec![vec![first], vec![second]],
        )
    }

    #[test]
    fn rejects_invalid_plan_structure() {
        type PlanValidationCase = (&'static str, fn(&mut RunPlan), &'static str);

        let cases: [PlanValidationCase; 7] = [
            (
                "duplicate planned target",
                |plan| plan.targets.push(plan.targets[0].clone()),
                "contains duplicate targets",
            ),
            (
                "empty layer",
                |plan| plan.execution_layers.push(Vec::new()),
                "execution layer 2 is empty",
            ),
            (
                "unknown layer target",
                |plan| plan.execution_layers[0].push(target("api:unknown")),
                "reference unknown target 'api:unknown'",
            ),
            (
                "duplicate layer target",
                |plan| plan.execution_layers[1].push(target("api:prepare")),
                "contain duplicate target 'api:prepare'",
            ),
            (
                "omitted target",
                |plan| {
                    plan.execution_layers.pop();
                },
                "omit planned target(s): api:test",
            ),
            (
                "missing dependency",
                |plan| plan.targets[1].depends_on.push(target("api:unknown")),
                "depends on missing target 'api:unknown'",
            ),
            (
                "dependency in a later layer",
                |plan| plan.targets[0].depends_on.push(target("api:test")),
                "must execute after dependency 'api:test'",
            ),
        ];

        for (name, invalidate, expected) in cases {
            let mut invalid = plan();
            invalidate(&mut invalid);
            let error = validate_run_plan_structure(&invalid).expect_err(name);
            assert!(format!("{error:#}").contains(expected), "{name}: {error:#}");
        }
    }
}
