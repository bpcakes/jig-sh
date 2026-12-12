use super::*;

#[test]
fn invalid_runtime_config_is_repaired_without_dropping_tracker_ownership() {
    let _guard = lock_env();
    let temp = tempdir().unwrap();
    let template = materialize_template_worktree();

    for update in [false, true] {
        let repo = temp.path().join(if update { "update" } else { "readopt" });
        fs::create_dir_all(&repo).unwrap();
        run_adopt(footprint_adopt_opts(&repo, template.path(), false, false)).unwrap();
        add_project_runtime_tables(&repo);

        let config_path = repo.join(".jig.toml");
        let mut config =
            toml::from_str::<toml::Value>(&fs::read_to_string(&config_path).unwrap()).unwrap();
        config
            .as_table_mut()
            .unwrap()
            .insert("commands".into(), toml::Value::String("invalid".into()));
        fs::write(&config_path, toml::to_string_pretty(&config).unwrap()).unwrap();
        assert!(jig_context::RepoContext::validate_config_file(&repo).is_err());

        if update {
            run_update(update_opts(&repo, template.path(), false)).unwrap();
        } else {
            run_adopt(footprint_adopt_opts(&repo, template.path(), false, true)).unwrap();
        }

        let repaired =
            toml::from_str::<toml::Value>(&fs::read_to_string(repo.join(".jig.toml")).unwrap())
                .unwrap();
        assert!(repaired["commands"].as_table().is_some());
        assert!(repaired["commands"]["api_test_command"].as_str().is_some());
        assert_tracker_ownership(&repaired);
        jig_context::RepoContext::load_from(&repo).unwrap();
    }
}

#[test]
fn update_does_not_enable_tracker_ownership_when_it_was_never_declared() {
    let _guard = lock_env();
    let temp = tempdir().unwrap();
    let template = materialize_template_worktree();

    for minimal in [true, false] {
        let repo = temp.path().join(if minimal { "minimal" } else { "full" });
        fs::create_dir_all(&repo).unwrap();
        run_adopt(footprint_adopt_opts(&repo, template.path(), minimal, false)).unwrap();

        run_update(update_opts(&repo, template.path(), false)).unwrap();

        let config =
            toml::from_str::<toml::Value>(&fs::read_to_string(repo.join(".jig.toml")).unwrap())
                .unwrap();
        assert!(config.get("work").is_none());
        assert!(config["repository"].get("tracker").is_none());
        jig_context::RepoContext::load_from(&repo).unwrap();
    }
}

#[test]
fn update_and_readoption_refuse_to_delete_invalid_tracker_ownership() {
    let _guard = lock_env();
    let temp = tempdir().unwrap();
    let template = materialize_template_worktree();
    for refresh in ["update", "readopt"] {
        for minimal in [false, true] {
            let repo = temp.path().join(format!("{refresh}-{minimal}"));
            fs::create_dir_all(&repo).unwrap();
            run_adopt(footprint_adopt_opts(&repo, template.path(), minimal, false)).unwrap();
            let config_path = repo.join(".jig.toml");
            let mut config =
                toml::from_str::<toml::Value>(&fs::read_to_string(&config_path).unwrap()).unwrap();
            config["repository"]
                .as_table_mut()
                .unwrap()
                .insert("tracker".into(), toml::Value::from("linear"));
            let authored = toml::to_string_pretty(&config).unwrap();
            fs::write(&config_path, &authored).unwrap();

            let error = if refresh == "update" {
                run_update(update_opts(&repo, template.path(), false)).unwrap_err()
            } else {
                run_adopt(footprint_adopt_opts(&repo, template.path(), minimal, true)).unwrap_err()
            };

            assert!(
                error
                    .to_string()
                    .contains("existing [repository].tracker is invalid"),
                "{error:#}"
            );
            assert_eq!(fs::read_to_string(config_path).unwrap(), authored);
        }
    }
}
