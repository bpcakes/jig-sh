use super::*;

pub(super) fn adopt_repo_for_test(repo: &Path, template: &Path, template_mode: TemplateMode) {
    run_adopt(AdoptOpts {
        template_mode: Some(template_mode),
        answers: AnswerOpts {
            repo_name: Some("demo".into()),
            backend_language: Some(BackendLanguage::Rust),
            sqlx_enabled: Some(false),
            ..AnswerOpts::default()
        },
        ..options::adopt_from(repo.to_path_buf(), template)
    })
    .unwrap();
}

pub(super) fn downgrade_to_contract_eight(repo: &Path) {
    let manifest_path = repo.join(".agent/jig-contract.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    manifest["contract_version"] = serde_json::json!(8);
    fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let ctx = jig_context::RepoContext::load_from_root(repo.to_path_buf()).unwrap();
    assert_eq!(ctx.contract_version(), 8);
}
