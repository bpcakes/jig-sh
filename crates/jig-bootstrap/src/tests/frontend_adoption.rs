use super::*;

fn vite_spa(name: &str, dir: &str) -> FrontendApp {
    FrontendApp {
        name: name.into(),
        dir: dir.into(),
        coverage_threshold: 80,
        kind: "vite".into(),
        role: "spa".into(),
    }
}

fn init_with_web_answers(repo: &Path, template: &Path, answers: AnswerOpts) -> Result<InitReport> {
    run_init(InitOpts {
        path: repo.to_path_buf(),
        scaffold: ScaffoldOpts::default(),
        template: Some(template.display().to_string()),
        template_mode: None,
        vcs_ref: None,
        force: false,
        // File fixtures exercise supplied answers without any CLI defaults.
        defaults: answers.answers_file.is_none(),
        no_input: true,
        no_vault: true,
        answers,
    })
}

#[track_caller]
fn init_web_fixture(
    repo: &Path,
    template: &Path,
    repo_name: impl Into<String>,
    package_manager: &str,
) {
    init_with_web_answers(
        repo,
        template,
        AnswerOpts {
            repo_name: Some(repo_name.into()),
            sqlx_enabled: Some(false),
            web_package_manager: Some(package_manager.into()),
            frontend_apps: vec![vite_spa("web", "apps/web")],
            ..AnswerOpts::default()
        },
    )
    .unwrap();
}

#[cfg(unix)]
struct GeneratedWebCheckScripts {
    files: [GeneratedScript; 2],
}

#[cfg(unix)]
struct GeneratedScript {
    name: &'static str,
    contents: Vec<u8>,
    mode: u32,
}

#[cfg(unix)]
fn generated_web_check_scripts(package_manager: &str) -> GeneratedWebCheckScripts {
    use std::os::unix::fs::PermissionsExt;

    // Nextest isolates tests by process. Render just the requested manager.
    let fixture_root = tempdir().unwrap();
    let template = materialize_template_worktree();
    let repo = fixture_root
        .path()
        .join(format!("generated-web-check-{package_manager}"));
    init_web_fixture(
        &repo,
        template.path(),
        format!("generated-{package_manager}-fixture"),
        package_manager,
    );

    GeneratedWebCheckScripts {
        files: ["check-webapps.sh", "web-node.cjs"].map(|name| {
            let path = repo.join("scripts").join(name);
            GeneratedScript {
                name,
                contents: fs::read(&path).unwrap(),
                mode: fs::metadata(path).unwrap().permissions().mode() & 0o777,
            }
        }),
    }
}

#[cfg(unix)]
impl GeneratedWebCheckScripts {
    fn install(&self, repo: &Path) {
        use std::os::unix::fs::PermissionsExt;

        let scripts = repo.join("scripts");
        fs::create_dir_all(&scripts).unwrap();
        for file in &self.files {
            let path = scripts.join(file.name);
            fs::write(&path, &file.contents).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(file.mode)).unwrap();
        }
    }
}

fn assert_text_contains_all(contents: &str, expected: &[&str]) {
    for value in expected {
        assert!(contents.contains(value), "missing expected text: {value}");
    }
}

fn assert_text_contains_none(contents: &str, forbidden: &[&str]) {
    for value in forbidden {
        assert!(!contents.contains(value), "found forbidden text: {value}");
    }
}

fn assert_text_occurrences(contents: &str, expected: &[(&str, usize)]) {
    for (value, count) in expected {
        assert_eq!(
            contents.matches(value).count(),
            *count,
            "unexpected count for {value}"
        );
    }
}

fn assert_environment_contains_all(environment: &str, expected: &[&str]) {
    for value in expected {
        assert!(
            environment.lines().any(|line| line == *value),
            "missing environment entry {value}"
        );
    }
}

fn assert_environment_contains_none(environment: &str, forbidden_prefixes: &[&str]) {
    for prefix in forbidden_prefixes {
        assert!(
            !environment.lines().any(|line| line.starts_with(prefix)),
            "found forbidden environment entry {prefix}"
        );
    }
}

fn assert_output_succeeded(label: &str, output: &std::process::Output) {
    assert!(
        output.status.success(),
        "{label} failed with {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn assert_output_failed(label: &str, output: &std::process::Output) {
    assert!(
        !output.status.success(),
        "{label} unexpectedly succeeded\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn assert_dependency_readiness(label: &str, actual: bool, expected: bool) {
    assert_eq!(
        actual, expected,
        "unexpected dependency readiness for {label}"
    );
}

fn assert_json_array_contains(value: &serde_json::Value, expected: &str) {
    assert!(
        value
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item.as_str().is_some_and(|item| item.contains(expected))),
        "missing array value containing {expected}"
    );
}

fn assert_json_array_contains_none(value: &serde_json::Value, forbidden: &str) {
    assert!(
        value
            .as_array()
            .unwrap()
            .iter()
            .all(|item| !item.as_str().is_some_and(|item| item.contains(forbidden))),
        "found array value containing {forbidden}"
    );
}

#[cfg(unix)]
fn wait_for_positive_pid_file(
    path: &std::path::Path,
    timeout: std::time::Duration,
) -> std::result::Result<u32, String> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let observation = match fs::read_to_string(path) {
            Ok(contents) => match contents.trim().parse::<u32>() {
                Ok(pid) if pid > 0 => return Ok(pid),
                Ok(pid) => format!("invalid non-positive PID {pid}"),
                Err(error) => format!("unparseable contents {contents:?}: {error}"),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                "file does not exist yet".to_owned()
            }
            Err(error) => format!("could not read file: {error}"),
        };
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for a parseable PID in {} ({observation})",
                path.display()
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

mod adoption_validation;
mod configuration;
#[cfg(unix)]
mod dependency_receipts;
#[cfg(unix)]
mod dependency_state;
#[cfg(unix)]
mod install_locking;
#[cfg(unix)]
mod node_fixture;
#[cfg(unix)]
mod pnpm;
mod workflows;
#[cfg(unix)]
mod yarn;

mod coverage;
