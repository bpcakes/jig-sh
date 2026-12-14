//! Dependency validation and deterministic execution order for repository catalogs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;

use anyhow::{Result, bail};
use jig_contract::{ActionEffect, ActionIntent, ActionSpec, TargetId};

type Graph<'a, K> = BTreeMap<&'a K, &'a [K]>;

/// Callers resolve the full dependency closure first. Removing a whole layer
/// together keeps independent nodes in key order and dependents in later layers.
/// A stalled graph retains the edges needed for the caller's cycle diagnostic.
fn layers<'a, K: Ord>(mut pending: Graph<'a, K>) -> Result<Vec<Vec<&'a K>>, Graph<'a, K>> {
    let mut layers = Vec::new();
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .filter(|(_, dependencies)| dependencies.iter().all(|id| !pending.contains_key(id)))
            .map(|(&id, _)| id)
            .collect::<Vec<_>>();
        if ready.is_empty() {
            return Err(pending);
        }
        for id in &ready {
            pending.remove(id);
        }
        layers.push(ready);
    }
    Ok(layers)
}

pub(super) fn validate<K: Ord + Display, V>(
    record_label: &str,
    cycle_label: &str,
    records: &BTreeMap<K, V>,
    dependencies: impl Fn(&V) -> &[K],
) -> Result<()> {
    let mut graph = BTreeMap::new();
    for (id, record) in records {
        let mut seen = BTreeSet::new();
        let edges = dependencies(record);
        for dependency in edges {
            if dependency == id {
                bail!("{record_label} '{id}' cannot depend on itself");
            }
            if !records.contains_key(dependency) {
                bail!("{record_label} '{id}' depends on unknown {record_label} '{dependency}'");
            }
            if !seen.insert(dependency) {
                bail!("{record_label} '{id}' repeats dependency '{dependency}'");
            }
        }
        graph.insert(id, edges);
    }
    if let Err(blocked) = layers(graph) {
        bail!("{cycle_label} dependency cycle: {}", cycle_path(&blocked));
    }
    Ok(())
}

fn cycle_path<K: Ord + Display>(blocked: &Graph<'_, K>) -> String {
    let mut current = *blocked.keys().next().expect("a stalled graph is non-empty");
    let mut path = Vec::new();
    let mut positions = BTreeMap::new();
    loop {
        if let Some(start) = positions.insert(current, path.len()) {
            path.push(current.to_string());
            return path[start..].join(" -> ");
        }
        path.push(current.to_string());
        current = blocked[current]
            .iter()
            .find(|dependency| blocked.contains_key(*dependency))
            .expect("every blocked node has a remaining dependency");
    }
}

pub(super) fn action_layers(graph: Graph<'_, TargetId>) -> Result<Vec<Vec<&TargetId>>> {
    layers(graph).map_err(|blocked| {
        let targets = blocked.keys().map(ToString::to_string).collect::<Vec<_>>();
        anyhow::anyhow!("action dependency cycle among: {}", targets.join(", "))
    })
}

/// Verify a selection before a repository catalog exists, including every
/// prerequisite its checks will execute.
pub fn validate_read_only_check_closure<'a, 'b>(
    actions: impl IntoIterator<Item = &'a ActionSpec>,
    targets: impl IntoIterator<Item = &'b TargetId>,
) -> Result<()> {
    read_only_check_layers(actions, targets).map(drop)
}

pub(super) fn read_only_check_layers<'a, 'b>(
    actions: impl IntoIterator<Item = &'a ActionSpec>,
    targets: impl IntoIterator<Item = &'b TargetId>,
) -> Result<Vec<Vec<&'a TargetId>>> {
    let mut actions_by_target = BTreeMap::new();
    for action in actions {
        if actions_by_target.insert(&action.target, action).is_some() {
            bail!("duplicate target '{}'", action.target);
        }
    }

    let mut pending = targets.into_iter().collect::<Vec<_>>();
    let mut graph = BTreeMap::new();
    while let Some(target) = pending.pop() {
        if graph.contains_key(target) {
            continue;
        }
        let action = actions_by_target
            .get(target)
            .ok_or_else(|| anyhow::anyhow!("selected target '{target}' is not defined"))?;
        if action.intent != ActionIntent::Check
            || !action.effects.contains(&ActionEffect::ReadOnly)
            || action.effects.contains(&ActionEffect::Worktree)
            || action.effects.contains(&ActionEffect::External)
        {
            bail!(
                "target '{target}' is not a read-only check; use the action-specific command or `jig run` with `--approve-effect` for {:?} actions with {:?} effects",
                action.intent,
                action.effects
            );
        }
        graph.insert(&action.target, action.depends_on.as_slice());
        pending.extend(&action.depends_on);
    }

    action_layers(graph)
}

#[cfg(test)]
mod tests {
    use jig_contract::{ActionEffect, ActionIntent, ActionRunner, ActionSpec};

    use super::{read_only_check_layers, validate, validate_read_only_check_closure};

    fn check(name: &str, dependencies: &[&str]) -> ActionSpec {
        let mut action = ActionSpec::new(
            name.parse().unwrap(),
            ActionIntent::Check,
            ActionRunner::command("test_command"),
        );
        action.effects.push(ActionEffect::ReadOnly);
        action.depends_on = dependencies.iter().map(|id| id.parse().unwrap()).collect();
        action
    }

    #[test]
    fn check_layers_sort_siblings_and_visit_shared_dependencies_once() {
        let actions = [
            check("api:test", &["api:lint", "api:fmt"]),
            check("api:lint", &["api:prepare"]),
            check("api:fmt", &["api:prepare"]),
            check("api:prepare", &[]),
            check("api:other", &["api:other"]),
        ];
        let layers = read_only_check_layers(&actions, [&actions[0].target]).unwrap();
        assert_eq!(
            layers,
            [
                vec![&actions[3].target],
                vec![&actions[2].target, &actions[1].target],
                vec![&actions[0].target],
            ]
        );
    }

    #[test]
    fn read_only_checks_require_every_transitive_dependency() {
        let test = check("api:test", &["api:lint"]);
        let lint = check("api:lint", &["api:prepare"]);
        let error = validate_read_only_check_closure([&test, &lint], [&test.target]).unwrap_err();
        assert_eq!(
            error.to_string(),
            "selected target 'api:prepare' is not defined"
        );

        let mut prepare = check("api:prepare", &[]);
        prepare.effects.push(ActionEffect::Worktree);
        let error =
            validate_read_only_check_closure([&test, &lint, &prepare], [&test.target]).unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("target 'api:prepare' is not a read-only check")
        );
    }

    #[test]
    fn catalog_cycles_exclude_blocked_dependents_but_planning_lists_them() {
        let actions = [
            check("api:all", &["api:test"]),
            check("api:lint", &["api:test"]),
            check("api:test", &["api:lint"]),
        ];
        let records = actions
            .iter()
            .map(|action| (action.target.clone(), action))
            .collect();
        let error =
            validate("target", "action", &records, |action| &action.depends_on).unwrap_err();
        assert_eq!(
            error.to_string(),
            "action dependency cycle: api:test -> api:lint -> api:test"
        );

        let error = validate_read_only_check_closure(&actions, [&actions[0].target]).unwrap_err();
        assert_eq!(
            error.to_string(),
            "action dependency cycle among: api:all, api:lint, api:test"
        );
    }
}
