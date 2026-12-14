use super::*;

#[test]
fn missing_agent_tooling_uses_jig_skills_defaults() {
    let temp = tempdir().unwrap();
    fs::create_dir_all(temp.path().join(".agent")).unwrap();
    fs::write(
        temp.path().join(".jig.toml"),
        r#"_src_path = "/tmp/template"
_commit = "abc123"
repo_name = "demo"
default_branch = "main"
jig_version = "0.2.0-beta.1"
"#,
    )
    .unwrap();
    fs::write(
        temp.path().join(".agent/jig-contract.json"),
        serde_json::to_string_pretty(&json!({
            "contract_version": 3,
            "tool_namespace": "jig",
            "jig_version": "0.2.0-beta.1",
            "required_commands": ["contract_check_command"],
            "tools": [],
        }))
        .unwrap(),
    )
    .unwrap();

    let ctx = RepoContext::load_from(temp.path()).unwrap();
    let marketplaces = ctx.codex_marketplaces();
    assert_eq!(marketplaces.len(), 1);
    assert_eq!(marketplaces[0].id, "jig-skills");
    assert_eq!(marketplaces[0].source, "bpcakes/jig-skills");
    assert_eq!(
        marketplaces[0].plugins,
        vec![
            "jig-rust@jig-skills",
            "jig-swift@jig-skills",
            "jig-typescript@jig-skills",
        ]
    );
}

#[test]
fn explicit_agent_tooling_config_is_loaded() {
    let temp = tempdir().unwrap();
    fs::create_dir_all(temp.path().join(".agent")).unwrap();
    fs::write(
        temp.path().join(".jig.toml"),
        r#"_src_path = "/tmp/template"
_commit = "abc123"
repo_name = "demo"
default_branch = "main"
jig_version = "0.2.0-beta.1"

[[agent_tooling.codex.marketplaces]]
id = "local-skills"
source = "../jig-skills"
plugins = ["local-rust@local-skills"]
"#,
    )
    .unwrap();
    fs::write(
        temp.path().join(".agent/jig-contract.json"),
        serde_json::to_string_pretty(&json!({
            "contract_version": 3,
            "tool_namespace": "jig",
            "jig_version": "0.2.0-beta.1",
            "required_commands": ["contract_check_command"],
            "tools": [],
        }))
        .unwrap(),
    )
    .unwrap();

    let ctx = RepoContext::load_from(temp.path()).unwrap();
    let marketplaces = ctx.codex_marketplaces();
    assert_eq!(marketplaces.len(), 1);
    assert_eq!(marketplaces[0].id, "local-skills");
    assert_eq!(marketplaces[0].source, "../jig-skills");
    assert_eq!(marketplaces[0].plugins, vec!["local-rust@local-skills"]);
}
