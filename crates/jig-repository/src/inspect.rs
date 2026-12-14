use std::collections::BTreeMap;

use anyhow::{Result, bail};
use jig_context::RepoContext;
use jig_contract::freshness::{
    InspectedInputsPolicyV1, InspectedSourceStateV1, TARGET_FRESHNESS_CONTRACT_VERSION,
    TargetFreshnessPolicyInspectionV1, TargetFreshnessPolicyModeV1,
};
use jig_contract::{
    ActionArgumentSpec, ActionEffect, ActionInputsPolicy, ActionIntent, ActionRunner,
    ActionSourceState, ActionSpec, ComponentId, ComponentSpec, FieldProvenance, ProfileId,
    ProfileSpec, ResultParser, TargetId,
};
use serde::Serialize;
use serde_json::Value;

use crate::surface::ResponseSurface;

use super::RepositoryCatalog;

#[derive(Clone, Debug)]
pub enum InspectRequest {
    Workspace,
    Components,
    Component(String),
    Targets,
    Target(String),
    Profiles,
    Profile(String),
}

#[derive(Serialize)]
struct CatalogInspection<'a> {
    ok: bool,
    schema_version: u32,
    workspace: WorkspaceSummary<'a>,
    #[serde(flatten)]
    subject: Subject<'a>,
}

#[derive(Serialize)]
#[serde(tag = "command")]
enum Subject<'a> {
    #[serde(rename = "info workspace")]
    Workspace {
        components: Vec<&'a ComponentSpec>,
        targets: Vec<TargetSummary<'a>>,
        profiles: Vec<&'a ProfileSpec>,
    },
    #[serde(rename = "info components")]
    Components {
        components: Vec<ComponentSummary<'a>>,
    },
    #[serde(rename = "info component")]
    Component {
        component: &'a ComponentSpec,
        targets: Vec<TargetSummary<'a>>,
    },
    #[serde(rename = "info targets")]
    Targets { targets: Vec<TargetSummary<'a>> },
    #[serde(rename = "info target")]
    Target { target: TargetSummary<'a> },
    #[serde(rename = "info profiles")]
    Profiles {
        default_check_profile: Option<&'a ProfileId>,
        profiles: Vec<&'a ProfileSpec>,
    },
    #[serde(rename = "info profile")]
    Profile {
        profile: &'a ProfileSpec,
        is_default_check_profile: bool,
    },
}

#[derive(Serialize)]
struct WorkspaceSummary<'a> {
    name: &'a str,
    root: &'a str,
    contract_version: u32,
    config_digest: &'a str,
    default_check_profile: Option<&'a ProfileId>,
    affected_ignore: &'a [String],
}

#[derive(Serialize)]
struct ComponentSummary<'a> {
    component: &'a ComponentSpec,
    target_count: usize,
}

#[derive(Serialize)]
struct TargetSummary<'a> {
    id: &'a TargetId,
    description: Option<&'a str>,
    intent: ActionIntent,
    effects: &'a [ActionEffect],
    runner: &'a ActionRunner,
    arguments: &'a BTreeMap<String, ActionArgumentSpec>,
    inputs: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    freshness_policy: Option<TargetFreshnessPolicyInspectionV1>,
    depends_on: &'a [TargetId],
    timeout_seconds: Option<u64>,
    result_parser: ResultParser,
    legacy_aliases: &'a [String],
}

pub fn inspect_repository(
    ctx: &RepoContext,
    request: InspectRequest,
    surface: ResponseSurface,
) -> Result<Value> {
    let catalog = RepositoryCatalog::from_context(ctx)?;
    inspect_catalog(
        &catalog,
        ctx.repo_name(),
        &ctx.root().display().to_string(),
        request,
        surface,
    )
}

fn inspect_catalog(
    catalog: &RepositoryCatalog,
    workspace_name: &str,
    workspace_root: &str,
    request: InspectRequest,
    surface: ResponseSurface,
) -> Result<Value> {
    let target_summary = |action| target_value(catalog, action, surface);
    let all_targets = || catalog.actions().map(target_summary).collect();
    let subject = match request {
        InspectRequest::Workspace => Subject::Workspace {
            components: catalog.components().collect(),
            targets: all_targets(),
            profiles: catalog.profiles().collect(),
        },
        InspectRequest::Components => Subject::Components {
            components: catalog
                .components()
                .map(|component| ComponentSummary {
                    component,
                    target_count: catalog
                        .actions()
                        .filter(|action| action.target.component == component.id)
                        .count(),
                })
                .collect(),
        },
        InspectRequest::Component(id) => {
            let id = ComponentId::parse(id)?;
            let Some(component) = catalog.component(&id) else {
                bail!("unknown component '{id}'");
            };
            Subject::Component {
                component,
                targets: catalog
                    .actions()
                    .filter(|action| action.target.component == id)
                    .map(target_summary)
                    .collect(),
            }
        }
        InspectRequest::Targets => Subject::Targets {
            targets: all_targets(),
        },
        InspectRequest::Target(target) => {
            let target: TargetId = target.parse()?;
            let Some(action) = catalog.action(&target) else {
                bail!("unknown target '{target}'");
            };
            Subject::Target {
                target: target_summary(action),
            }
        }
        InspectRequest::Profiles => Subject::Profiles {
            default_check_profile: catalog.default_check_profile(),
            profiles: catalog.profiles().collect(),
        },
        InspectRequest::Profile(profile) => {
            let profile = ProfileId::parse(profile)?;
            let Some(spec) = catalog.profile(&profile) else {
                bail!("unknown profile '{profile}'");
            };
            Subject::Profile {
                profile: spec,
                is_default_check_profile: catalog.default_check_profile() == Some(&profile),
            }
        }
    };
    Ok(serde_json::to_value(CatalogInspection {
        ok: true,
        schema_version: 1,
        workspace: WorkspaceSummary {
            name: workspace_name,
            root: workspace_root,
            contract_version: catalog.contract_version(),
            config_digest: catalog.config_digest(),
            default_check_profile: catalog.default_check_profile(),
            affected_ignore: catalog.affected_ignore(),
        },
        subject,
    })?)
}

fn target_value<'a>(
    catalog: &'a RepositoryCatalog,
    action: &'a ActionSpec,
    surface: ResponseSurface,
) -> TargetSummary<'a> {
    TargetSummary {
        id: &action.target,
        description: action.description.as_deref(),
        intent: action.intent,
        effects: &action.effects,
        runner: &action.runner,
        arguments: &action.arguments,
        inputs: &action.inputs,
        freshness_policy: match surface {
            ResponseSurface::Standard => None,
            ResponseSurface::AgentV1 => {
                Some(freshness_policy_value(catalog.contract_version(), action))
            }
        },
        depends_on: &action.depends_on,
        timeout_seconds: action.timeout_seconds,
        result_parser: action.result_parser,
        legacy_aliases: catalog.aliases_for_target(&action.target),
    }
}

fn freshness_policy_value(
    contract_epoch: u32,
    action: &ActionSpec,
) -> TargetFreshnessPolicyInspectionV1 {
    if contract_epoch < TARGET_FRESHNESS_CONTRACT_VERSION {
        return TargetFreshnessPolicyInspectionV1 {
            contract_epoch,
            mode: TargetFreshnessPolicyModeV1::LegacyGlobal,
            inputs_policy: InspectedInputsPolicyV1 {
                effective: ActionInputsPolicy::WholeRepository,
                defaulted: true,
                provenance: None,
            },
            source_state: InspectedSourceStateV1 {
                effective: ActionSourceState::Git,
                defaulted: true,
                provenance: None,
            },
        };
    }

    let inputs_provenance = action.provenance.get("inputs_policy").copied();
    let source_provenance = action.provenance.get("source_state").copied();
    let inputs_policy = action.inputs_policy.unwrap_or_default();
    let source_state = action.source_state.unwrap_or_default();
    TargetFreshnessPolicyInspectionV1 {
        contract_epoch,
        mode: TargetFreshnessPolicyModeV1::TargetFreshnessV1,
        inputs_policy: InspectedInputsPolicyV1 {
            effective: inputs_policy,
            defaulted: action.inputs_policy.is_none()
                || (inputs_policy == ActionInputsPolicy::WholeRepository
                    && inputs_provenance == Some(FieldProvenance::Inferred)),
            provenance: inputs_provenance,
        },
        source_state: InspectedSourceStateV1 {
            effective: source_state,
            defaulted: action.source_state.is_none()
                || (source_state == ActionSourceState::Git
                    && source_provenance == Some(FieldProvenance::Inferred)),
            provenance: source_provenance,
        },
    }
}

#[cfg(test)]
mod tests {
    use jig_contract::{
        ActionEffect, ActionInputsPolicy, ActionIntent, ActionRunner, ActionSourceState,
        ActionSpec, ComponentId, ComponentSpec, FieldProvenance, ProfileId, ProfileSpec, TargetId,
    };

    use super::{InspectRequest, ResponseSurface, inspect_catalog};
    use crate::RepositoryCatalog;

    fn fixture() -> RepositoryCatalog {
        let components = [
            ComponentSpec::new(ComponentId::parse("api").unwrap(), "api"),
            ComponentSpec::new(ComponentId::parse("web").unwrap(), "web"),
        ];
        let api_target: TargetId = "api:test".parse().unwrap();
        let web_target: TargetId = "web:test".parse().unwrap();
        let mut api = ActionSpec::new(
            api_target.clone(),
            ActionIntent::Check,
            ActionRunner::command("go_test_command"),
        );
        api.effects.push(ActionEffect::ReadOnly);
        let mut web = ActionSpec::new(
            web_target.clone(),
            ActionIntent::Check,
            ActionRunner::command("typescript_test_command"),
        );
        web.effects.push(ActionEffect::ReadOnly);
        let profile_id = ProfileId::parse("verify").unwrap();
        let profile = ProfileSpec::new(profile_id.clone(), vec![api_target, web_target]);
        RepositoryCatalog::from_native(
            6,
            "sha256:config",
            &components,
            &[api, web],
            &[profile],
            Some(&profile_id),
        )
        .unwrap()
    }

    fn freshness_fixture() -> RepositoryCatalog {
        let component = ComponentSpec::new(ComponentId::parse("api").unwrap(), "api");
        let defaulted_target: TargetId = "api:check".parse().unwrap();
        let explicit_target: TargetId = "api:test".parse().unwrap();
        let mut defaulted = ActionSpec::new(
            defaulted_target.clone(),
            ActionIntent::Check,
            ActionRunner::Argv {
                program: "check-command".into(),
                args: Vec::new(),
                working_directory: None,
                environment: Default::default(),
            },
        );
        defaulted.effects.push(ActionEffect::ReadOnly);
        defaulted.inputs_policy = Some(ActionInputsPolicy::WholeRepository);
        defaulted.source_state = Some(ActionSourceState::Git);
        defaulted
            .provenance
            .insert("inputs_policy".into(), FieldProvenance::Inferred);
        defaulted
            .provenance
            .insert("source_state".into(), FieldProvenance::Inferred);

        let mut explicit = ActionSpec::new(
            explicit_target.clone(),
            ActionIntent::Check,
            ActionRunner::Argv {
                program: "test-command".into(),
                args: Vec::new(),
                working_directory: None,
                environment: Default::default(),
            },
        );
        explicit.effects.push(ActionEffect::ReadOnly);
        explicit.inputs.push("api/**".into());
        explicit.inputs_policy = Some(ActionInputsPolicy::Exhaustive);
        explicit.source_state = Some(ActionSourceState::Worktree);
        explicit
            .provenance
            .insert("inputs_policy".into(), FieldProvenance::Declared);
        explicit
            .provenance
            .insert("source_state".into(), FieldProvenance::Declared);

        let profile_id = ProfileId::parse("verify").unwrap();
        let profile = ProfileSpec::new(profile_id.clone(), vec![defaulted_target, explicit_target]);
        RepositoryCatalog::from_native(
            8,
            "sha256:config",
            &[component],
            &[defaulted, explicit],
            &[profile],
            Some(&profile_id),
        )
        .unwrap()
    }

    #[test]
    fn omitted_policy_fields_follow_runtime_defaults() {
        let action = jig_contract::ActionSpec::new(
            "api:test".parse().unwrap(),
            ActionIntent::Check,
            ActionRunner::command("api_test_command"),
        );
        let policy = super::freshness_policy_value(8, &action);
        assert_eq!(
            policy.inputs_policy.effective,
            ActionInputsPolicy::default()
        );
        assert_eq!(policy.source_state.effective, ActionSourceState::default());
        assert!(policy.inputs_policy.defaulted && policy.source_state.defaulted);
        assert!(policy.inputs_policy.provenance.is_none());
        assert!(policy.source_state.provenance.is_none());
    }

    #[test]
    fn component_and_target_views_keep_target_identity_structured() {
        let component = inspect_catalog(
            &fixture(),
            "ExampleProject",
            "/repo",
            InspectRequest::Component("api".into()),
            ResponseSurface::Standard,
        )
        .unwrap();
        assert_eq!(component["component"]["id"], "api");
        assert_eq!(component["targets"][0]["id"]["component"], "api");
        assert_eq!(component["targets"][0]["id"]["action"], "test");

        let targets = inspect_catalog(
            &fixture(),
            "ExampleProject",
            "/repo",
            InspectRequest::Targets,
            ResponseSurface::Standard,
        )
        .unwrap();
        assert_eq!(targets["targets"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn unknown_inspection_addresses_fail_explicitly() {
        let error = inspect_catalog(
            &fixture(),
            "ExampleProject",
            "/repo",
            InspectRequest::Target("worker:test".into()),
            ResponseSurface::Standard,
        )
        .unwrap_err()
        .to_string();
        assert_eq!(error, "unknown target 'worker:test'");
    }

    #[test]
    fn inspection_surfaces_differ_only_in_target_freshness_policy() {
        let catalog = freshness_fixture();
        for (request, command) in [
            (InspectRequest::Workspace, "info workspace"),
            (InspectRequest::Components, "info components"),
            (InspectRequest::Component("api".into()), "info component"),
            (InspectRequest::Targets, "info targets"),
            (InspectRequest::Target("api:test".into()), "info target"),
            (InspectRequest::Profiles, "info profiles"),
            (InspectRequest::Profile("verify".into()), "info profile"),
        ] {
            let inspect = |surface| {
                inspect_catalog(
                    &catalog,
                    "ExampleProject",
                    "/repo",
                    request.clone(),
                    surface,
                )
                .unwrap()
            };
            let standard = inspect(ResponseSurface::Standard);
            assert_eq!(standard["ok"], true);
            assert_eq!(standard["schema_version"], 1);
            assert_eq!(standard["command"], command);
            assert_eq!(standard["workspace"]["name"], "ExampleProject");

            let mut agent = inspect(ResponseSurface::AgentV1);
            let strip_policy = |target: &mut serde_json::Value| {
                let policy = target.as_object_mut().unwrap().remove("freshness_policy");
                assert!(policy.unwrap().is_object(), "{command}");
            };
            if let Some(targets) = agent.get_mut("targets") {
                targets
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .for_each(strip_policy);
            }
            if let Some(target) = agent.get_mut("target") {
                strip_policy(target);
            }
            assert_eq!(standard, agent, "{command}");
        }
    }

    #[test]
    fn agent_projection_exposes_effective_policy_and_authored_defaulting() {
        let targets = inspect_catalog(
            &freshness_fixture(),
            "ExampleProject",
            "/repo",
            InspectRequest::Targets,
            ResponseSurface::AgentV1,
        )
        .unwrap();

        let defaulted = &targets["targets"][0]["freshness_policy"];
        assert_eq!(defaulted["contract_epoch"], 8);
        assert_eq!(defaulted["mode"], "target_freshness_v1");
        assert_eq!(defaulted["inputs_policy"]["effective"], "whole_repository");
        assert_eq!(defaulted["inputs_policy"]["defaulted"], true);
        assert_eq!(defaulted["inputs_policy"]["provenance"], "inferred");
        assert_eq!(defaulted["source_state"]["effective"], "git");
        assert_eq!(defaulted["source_state"]["defaulted"], true);
        assert_eq!(defaulted["source_state"]["provenance"], "inferred");

        let explicit = &targets["targets"][1]["freshness_policy"];
        assert_eq!(explicit["inputs_policy"]["effective"], "exhaustive");
        assert_eq!(explicit["inputs_policy"]["defaulted"], false);
        assert_eq!(explicit["inputs_policy"]["provenance"], "declared");
        assert_eq!(explicit["source_state"]["effective"], "worktree");
        assert_eq!(explicit["source_state"]["defaulted"], false);
        assert_eq!(explicit["source_state"]["provenance"], "declared");
        assert!(explicit.get("freshness").is_none());
        assert!(explicit.get("status").is_none());
    }

    #[test]
    fn agent_projection_marks_pre_freshness_contracts_as_legacy_global() {
        for request in [
            InspectRequest::Workspace,
            InspectRequest::Component("api".into()),
            InspectRequest::Targets,
            InspectRequest::Target("api:test".into()),
        ] {
            let output = inspect_catalog(
                &fixture(),
                "ExampleProject",
                "/repo",
                request,
                ResponseSurface::AgentV1,
            )
            .unwrap();
            let policy = if let Some(target) = output.get("target") {
                &target["freshness_policy"]
            } else {
                &output["targets"][0]["freshness_policy"]
            };
            assert_eq!(policy["contract_epoch"], 6);
            assert_eq!(policy["mode"], "legacy_global");
            assert_eq!(policy["inputs_policy"]["effective"], "whole_repository");
            assert_eq!(policy["inputs_policy"]["defaulted"], true);
            assert!(policy["inputs_policy"]["provenance"].is_null());
            assert_eq!(policy["source_state"]["effective"], "git");
            assert_eq!(policy["source_state"]["defaulted"], true);
            assert!(policy["source_state"]["provenance"].is_null());
        }
    }
}
