use super::*;

#[test]
fn contract_version_probe_keeps_manifest_path_and_parse_cause() {
    let temp = tempdir().unwrap();
    fs::create_dir(temp.path().join(".agent")).unwrap();
    let manifest_path = temp.path().join(".agent/jig-contract.json");
    for (body, cause) in [
        (
            r#"{"contract_version":8,"contract_version":7}"#,
            "duplicate JSON object key",
        ),
        (r#"{"contract_version":8"#, "EOF while parsing an object"),
        (r#"{"contract_version":"invalid"}"#, "invalid type"),
    ] {
        fs::write(&manifest_path, body).unwrap();
        let error = RepoContext::declared_contract_version_from_root(temp.path()).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("Failed to parse {}", manifest_path.display())
        );
        assert!(format!("{error:#}").contains(cause), "{error:#}");
    }
}

#[test]
fn contract_digest_uses_canonical_execution_authority() {
    let temp = tempdir().unwrap();
    TestRepoBuilder::new(temp.path()).write();
    let config_path = temp.path().join(".jig.toml");
    let original_source = fs::read_to_string(&config_path).unwrap();
    let config = load_config(&config_path).unwrap();
    let manifest_text = fs::read_to_string(temp.path().join(".agent/jig-contract.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest_text).unwrap();

    let expected = contract_source_digest(&config, &manifest).unwrap();
    fs::write(
        &config_path,
        format!(
            "{}\n[dev]\nproxy_port = 2456\n# local runtime settings and comments are not execution authority\n",
            original_source.trim_end()
        ),
    )
    .unwrap();
    let comment_only = load_config(&config_path).unwrap();
    assert_eq!(
        contract_source_digest(&comment_only, &manifest).unwrap(),
        expected
    );

    let changed_source = format!(
        "{}\n[commands]\nrust_test_command = \"cargo nextest run\"\n",
        original_source.trim_end()
    );
    fs::write(&config_path, changed_source).unwrap();
    let changed = load_config(&config_path).unwrap();
    assert_ne!(
        contract_source_digest(&changed, &manifest).unwrap(),
        expected
    );

    for authority_change in [
        "harness_footprint = \"minimal\"\n",
        "[[frontend_apps]]\nname = \"web\"\ndir = \"web\"\n",
    ] {
        fs::write(
            &config_path,
            format!("{}\n{authority_change}", original_source.trim_end()),
        )
        .unwrap();
        let changed = load_config(&config_path).unwrap();
        assert_ne!(
            contract_source_digest(&changed, &manifest).unwrap(),
            expected,
            "native contract-check input must participate in execution authority: {authority_change}"
        );
    }
}

#[test]
fn contract_digest_preserves_forward_compatible_manifest_fields() {
    let temp = tempdir().unwrap();
    TestRepoBuilder::new(temp.path())
        .tool(json!({
            "name": "jig.future",
            "kind": "native",
            "description": "Future-compatible fixture.",
            "future_policy": {"mode": "original"},
        }))
        .write();
    let path = temp.path().join(".agent/jig-contract.json");
    let original = RepoContext::load_from(temp.path()).unwrap();
    let mut manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    manifest["unmodeled_authority"] = json!("must not be dropped from the digest");
    manifest["tools"][0]["future_policy"]["mode"] = json!("changed");
    fs::write(&path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();

    let changed = RepoContext::load_from(temp.path()).unwrap();

    assert_ne!(changed.contract_digest(), original.contract_digest());
}

#[test]
fn v3_contracts_use_required_commands() {
    let temp = tempdir().unwrap();
    fs::create_dir_all(temp.path().join(".agent")).unwrap();
    fs::write(
        temp.path().join(".jig.toml"),
        r#"_src_path = "/tmp/template"
_commit = "abc123"
repo_name = "demo"
default_branch = "main"
jig_version = "0.2.0-beta.1"
bootstrap_command = "cargo fetch"
rust_fmt_check_command = "cargo fmt --check"
"#,
    )
    .unwrap();
    fs::write(
        temp.path().join(".agent/jig-contract.json"),
        serde_json::to_string_pretty(&json!({
            "contract_version": 3,
            "tool_namespace": "jig",
            "jig_version": "0.2.0-beta.1",
            "required_commands": ["bootstrap_command", "rust_fmt_check_command"],
            "tools": [],
        }))
        .unwrap(),
    )
    .unwrap();

    let ctx = RepoContext::load_from(temp.path()).unwrap();

    assert_eq!(ctx.contract_version(), 3);
    assert_eq!(
        ctx.required_commands(),
        ["bootstrap_command", "rust_fmt_check_command"]
    );
    assert_eq!(
        ctx.command_for_key("bootstrap_command").unwrap(),
        "cargo fetch"
    );
}

#[test]
fn missing_legacy_contract_check_command_stays_empty() {
    let temp = tempdir().unwrap();
    fs::create_dir_all(temp.path().join(".agent")).unwrap();
    fs::write(
        temp.path().join(".jig.toml"),
        r#"_src_path = "/tmp/template"
_commit = "abc123"
repo_name = "demo"
default_branch = "main"
jig_version = "0.2.0-beta.1"
rust_fmt_check_command = "cargo fmt --check"
rust_clippy_command = "cargo clippy"
rust_test_command = "cargo test"
"#,
    )
    .unwrap();
    fs::write(
        temp.path().join(".agent/jig-contract.json"),
        serde_json::to_string_pretty(&json!({
            "contract_version": 2,
            "tool_namespace": "jig",
            "jig_version": "0.2.0-beta.1",
            "required_commands": ["contract_check_command"],
            "tools": [],
        }))
        .unwrap(),
    )
    .unwrap();

    let ctx = RepoContext::load_from(temp.path()).unwrap();
    let error = ctx.command_for_key("contract_check_command").unwrap_err();

    assert!(
        error
            .to_string()
            .contains("contract_check_command is empty")
    );
}
