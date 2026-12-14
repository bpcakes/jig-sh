use std::{cell::Cell, fs, io::Cursor, path::Path};

use tempfile::tempdir;

use super::{InitInteractionPolicy, PRESETS, init_opts, prepare_merged_init_interaction};
use crate::test_env::lock_env;

fn copy_tree(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = destination.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn renders_from_one_frozen_answer_input_after_the_file_changes() {
    for case in PRESETS {
        let _guard = lock_env();
        let temp = tempdir().unwrap();
        let answers = temp.path().join("answers.toml");
        fs::write(
            &answers,
            r#"repo_name = "FrozenProject"
jig_version = "legacy-input"

[dev]
proxy_port = 2455
https_port = 2443
https = true
http2 = false
lan = true
tld = "test"
workspace_discovery = true
"#,
        )
        .unwrap();
        let destination = temp.path().join("repo");
        let template = temp.path().join("template");
        copy_tree(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join("templates/project"),
            &template.join("templates/project"),
        );
        let mut opts = case.with_answers(destination.to_str().unwrap(), &answers);
        opts.template = Some(template.display().to_string());
        let reads = Cell::new(0);
        let mut prepared = jig_bootstrap::PreparedInitAnswers::from_opts_at_with_reader(
            &opts.answers,
            temp.path(),
            |path| {
                reads.set(reads.get() + 1);
                fs::read_to_string(path)
            },
        )
        .unwrap();
        prepared.move_effective_to(&mut opts.answers).unwrap();
        prepare_merged_init_interaction(
            &mut opts,
            &mut prepared,
            InitInteractionPolicy::Strict {
                non_terminal: false,
            },
            &mut Cursor::new(Vec::<u8>::new()),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(reads.get(), 1);
        fs::write(
            &answers,
            "repo_name = \"ChangedProject\"\nunexpected_shape_authority = true\n",
        )
        .unwrap();

        jig_bootstrap::run_prepared_init(opts, prepared).unwrap();

        let rendered = fs::read_to_string(destination.join(".jig.toml")).unwrap();
        assert!(rendered.contains("repo_name = \"frozenproject\""));
        assert!(!rendered.contains("ChangedProject"));
        assert!(!rendered.contains("jig_version"));
        let rendered = toml::from_str::<toml::Value>(&rendered).unwrap();
        assert_eq!(rendered["dev"]["proxy_port"].as_integer(), Some(2455));
        assert_eq!(rendered["dev"]["https_port"].as_integer(), Some(2443));
        assert_eq!(rendered["dev"]["https"].as_bool(), Some(true));
        assert_eq!(rendered["dev"]["http2"].as_bool(), Some(false));
        assert_eq!(rendered["dev"]["lan"].as_bool(), Some(true));
        assert_eq!(rendered["dev"]["tld"].as_str(), Some("test"));
        assert_eq!(rendered["dev"]["workspace_discovery"].as_bool(), Some(true));
        assert_eq!(reads.get(), 1);
        assert!(
            destination
                .join("crates/frozenproject/src")
                .join(case.entrypoint)
                .is_file()
        );
    }
}

#[test]
fn bootstrap_guard_rejects_before_template_or_publication() {
    for case in PRESETS {
        let temp = tempdir().unwrap();
        let answers = temp.path().join("answers.toml");
        fs::write(&answers, "unexpected_shape_authority = true\n").unwrap();
        let destination = temp.path().join("ExampleProject");
        let mut opts = case.with_answers(destination.to_str().unwrap(), &answers);
        opts.template = Some("/missing/ExampleProject-template".into());

        let error = jig_bootstrap::run_init(opts).unwrap_err().to_string();

        assert!(error.contains(case.flag), "{error}");
        assert!(error.contains("unexpected_shape_authority"), "{error}");
        assert!(
            !error.contains("Failed to inspect template source"),
            "{error}"
        );
        assert!(!destination.exists());
    }
}

#[test]
fn existing_preset_init_still_rejects_invalid_authored_command_maps() {
    let temp = tempdir().unwrap();
    let answers = temp.path().join("answers.toml");
    fs::write(
        &answers,
        r#"repo_name = "ExampleProject"

[commands]
custom_check_command = 7

[repository]
default_check_profile = "verify"

[[repository.components]]
id = "custom"
root = "."

[[repository.actions]]
target = { component = "custom", action = "check" }
intent = "check"
effects = ["read_only", "process"]
runner = { kind = "command", command = "custom_check_command" }

[[repository.profiles]]
id = "verify"
targets = [{ component = "custom", action = "check" }]
"#,
    )
    .unwrap();
    let destination = temp.path().join("ExampleApplication");
    let mut opts = init_opts(&[
        "jig",
        "init",
        destination.to_str().unwrap(),
        "--preset",
        "rust-react",
        "--answers-file",
        answers.to_str().unwrap(),
        "--no-input",
        "--no-vault",
    ]);
    opts.template = Some("/missing/ExampleProject-template".into());

    let error = jig_bootstrap::run_init(opts).unwrap_err().to_string();

    assert!(
        error.contains(
            "complete authored [repository] model requires [commands] to be a table of string values"
        ),
        "{error}"
    );
    assert!(
        !error.contains("Failed to inspect template source"),
        "{error}"
    );
    assert!(!destination.exists());
}
