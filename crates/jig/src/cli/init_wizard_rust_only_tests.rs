use std::{fs, io::Cursor};

use jig_bootstrap::{InitOpts, PreparedInitAnswers, ScaffoldPreset};
use tempfile::tempdir;

use super::{
    InitInteractionPolicy, init_opts, preflight_init_package_manager_with, prepare_init_answers,
    prepare_init_interaction_with_io, prepare_init_interaction_with_terminal,
    prepare_merged_init_interaction,
};

#[path = "init_wizard_rust_only_tests/prepared.rs"]
mod prepared;
#[path = "init_wizard_rust_only_tests/rejections.rs"]
mod rejections;

struct RustPreset {
    flag: &'static str,
    preset: ScaffoldPreset,
    entrypoint: &'static str,
}

const PRESETS: [RustPreset; 2] = [
    RustPreset {
        flag: "rust-library",
        preset: ScaffoldPreset::RustLibrary,
        entrypoint: "lib.rs",
    },
    RustPreset {
        flag: "rust-cli",
        preset: ScaffoldPreset::RustCli,
        entrypoint: "main.rs",
    },
];

impl RustPreset {
    fn options(&self, destination: &str, flags: &[&str]) -> InitOpts {
        let mut args = vec![
            "jig",
            "init",
            destination,
            "--preset",
            self.flag,
            "--no-vault",
        ];
        args.extend_from_slice(flags);
        init_opts(&args)
    }

    fn with_answers(&self, destination: &str, path: &std::path::Path) -> InitOpts {
        self.options(
            destination,
            &["--answers-file", path.to_str().unwrap(), "--no-input"],
        )
    }
}

fn prepare(opts: &mut InitOpts) -> anyhow::Result<PreparedInitAnswers> {
    prepare_init_interaction_with_io(opts, &mut Cursor::new(Vec::<u8>::new()), &mut Vec::new())
}

#[test]
fn is_complete_in_strict_and_defaults_modes() {
    for case in PRESETS {
        for mode in ["--no-input", "--defaults"] {
            let mut opts = case.options("ExampleProject", &[mode]);

            prepare(&mut opts).unwrap();

            assert_eq!(opts.scaffold.preset, Some(case.preset));
            assert_eq!(opts.scaffold.db, None);
            assert!(!opts.scaffold.has_frontends());
            assert_eq!(
                opts.answers.backend_language,
                Some(jig_context::backend::BackendLanguage::Rust)
            );
            assert_eq!(opts.answers.sqlx_enabled, Some(false));
        }
    }
}

#[test]
fn is_complete_without_a_terminal() {
    for case in PRESETS {
        let mut opts = case.options("ExampleProject", &[]);
        let mut prepared = prepare_init_answers(&opts).unwrap();
        prepared.move_effective_to(&mut opts.answers).unwrap();

        prepare_merged_init_interaction(
            &mut opts,
            &mut prepared,
            InitInteractionPolicy::Strict { non_terminal: true },
            &mut Cursor::new(Vec::<u8>::new()),
            &mut Vec::new(),
        )
        .unwrap();

        assert_eq!(opts.scaffold.preset, Some(case.preset));
        assert_eq!(opts.answers.sqlx_enabled, Some(false));
    }
}

#[test]
fn interactive_mode_prompts_for_nothing() {
    for case in PRESETS {
        let mut opts = case.options("ExampleProject", &[]);
        let mut output = Vec::new();

        prepare_init_interaction_with_terminal(
            &mut opts,
            true,
            &mut Cursor::new(Vec::<u8>::new()),
            &mut output,
        )
        .unwrap();

        assert!(output.is_empty());
        assert_eq!(opts.scaffold.preset, Some(case.preset));
        assert_eq!(opts.answers.sqlx_enabled, Some(false));
    }
}

#[test]
fn accepts_supported_cli_authority() {
    for case in PRESETS {
        let mut opts = case.options(
            "ExampleProject",
            &[
                "--repo-name",
                "CliProject",
                "--default-branch",
                "trunk",
                "--ci-github-runner",
                "ubuntu-24.04",
                "--template",
                "/tmp/ExampleProject-template",
                "--template-mode",
                "committed",
                "--vcs-ref",
                "main",
                "--template-source-url",
                "https://example.com/ExampleProject.git",
                "--rust-crate-root",
                "crates",
                "--sqlx-enabled",
                "false",
                "--schema-dump-enabled",
                "false",
                "--rust-fmt-check-command",
                "cargo fmt --all -- --check",
                "--rust-clippy-command",
                "cargo clippy --workspace --all-targets --locked -- -D warnings",
                "--rust-test-command",
                "cargo test --workspace",
                "--rust-test-locked-command",
                "cargo test --workspace --locked",
                "--bootstrap-command",
                "cargo fetch",
                "--contract-check-command",
                "scripts/jig check contract",
                "--web-package-manager",
                "npm",
                "--application-contracts-enabled",
                "false",
                "--force",
                "--defaults",
            ],
        );

        prepare(&mut opts).unwrap();

        assert_eq!(opts.answers.repo_name.as_deref(), Some("CliProject"));
        assert_eq!(opts.answers.default_branch.as_deref(), Some("trunk"));
        assert_eq!(opts.answers.rust_crate_roots, ["crates"]);
        assert_eq!(opts.answers.sqlx_enabled, Some(false));
        assert_eq!(opts.answers.schema_dump_enabled, Some(false));
        assert_eq!(opts.answers.web_package_manager.as_deref(), Some("npm"));
    }
}

#[test]
fn accepts_the_complete_harness_only_answer_family() {
    for case in PRESETS {
        let temp = tempdir().unwrap();
        let answers = temp.path().join("answers.toml");
        fs::write(
            &answers,
            r#"repo_name = "ExampleProject"
default_branch = "trunk"
ci_github_runner = "ubuntu-24.04"
jig_version = "legacy-compatibility-input"
template_source_url = "https://example.com/ExampleProject.git"
harness_footprint = "full"
backend_language = "rust"
sqlx_enabled = false
rust_crate_roots = ["crates"]
schema_dump_enabled = false
bootstrap_command = "cargo fetch"
contract_check_command = "scripts/jig check contract"
rust_fmt_check_command = "cargo fmt --all -- --check"
rust_clippy_command = "cargo clippy --workspace --all-targets --locked -- -D warnings"
rust_test_command = "cargo test --workspace"
rust_test_locked_command = "cargo test --workspace --locked"
web_package_manager = "npm"
application_contracts_enabled = false
frontend_apps = []
frontend_workspace_roots = []

[vault]
scope = "repo"
scope_id = "scope_123"
allow_global = false

[execution]
command_timeout_seconds = 300
command_output_limit_bytes = 1048576

[agent_tooling.codex]
marketplaces = []

[dev]
proxy_port = 2455
https_port = 2443
https = false
http2 = true
lan = false
tld = "localhost"
workspace_discovery = false
"#,
        )
        .unwrap();
        let mut opts = case.options(
            "ExampleProject",
            &[
                "--answers-file",
                answers.to_str().unwrap(),
                "--template",
                "/tmp/ExampleProject-template",
                "--template-mode",
                "committed",
                "--vcs-ref",
                "main",
                "--force",
                "--no-input",
            ],
        );

        prepare(&mut opts).unwrap();

        assert_eq!(opts.answers.repo_name.as_deref(), Some("ExampleProject"));
        assert_eq!(opts.answers.default_branch.as_deref(), Some("trunk"));
        assert_eq!(opts.answers.web_package_manager.as_deref(), Some("npm"));
        assert_eq!(opts.answers.rust_crate_roots, ["crates"]);
    }
}

#[test]
fn applies_cli_precedence_before_policy_and_ignores_inert_package_manager() {
    for case in PRESETS {
        let temp = tempdir().unwrap();
        let answers = temp.path().join("answers.toml");
        fs::write(
            &answers,
            "sqlx_enabled = true\nweb_package_manager = \"npm\"\n",
        )
        .unwrap();
        let mut opts = case.options(
            "ExampleProject",
            &[
                "--answers-file",
                answers.to_str().unwrap(),
                "--sqlx-enabled",
                "false",
                "--no-input",
            ],
        );

        prepare(&mut opts).unwrap();
        preflight_init_package_manager_with(&opts, |_| false).unwrap();
        assert_eq!(opts.answers.sqlx_enabled, Some(false));
        assert_eq!(opts.answers.web_package_manager.as_deref(), Some("npm"));
    }
}

#[test]
fn ignores_inert_package_manager_from_cli() {
    for case in PRESETS {
        let mut opts = case.options(
            "ExampleProject",
            &["--web-package-manager", "npm", "--no-input"],
        );
        prepare(&mut opts).unwrap();

        preflight_init_package_manager_with(&opts, |_| false).unwrap();
    }
}
