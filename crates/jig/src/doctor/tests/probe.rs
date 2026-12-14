use std::fs;

use tempfile::tempdir;

use super::support::write_test_executable;
use crate::doctor::environment::DoctorEnvironment;
use crate::doctor::probe::ProbeRunner;
use crate::doctor::toolchains::version_probe_stdout;

#[test]
fn version_probe_uses_the_repo_and_only_the_requested_home() {
    let repo = tempdir().unwrap();
    let tools = tempdir().unwrap();
    let root = fs::canonicalize(repo.path()).unwrap();
    let bin = fs::canonicalize(tools.path()).unwrap();
    let executable = bin.join("version");
    write_test_executable(
        &executable,
        r#"#!/bin/sh
[ "$PWD" = "$1" ] && [ "$PATH" = "$2" ] || exit 1
[ "$TMPDIR" = "$TMP" ] && [ "$TMPDIR" = "$TEMP" ] && [ -d "$TMPDIR" ] || exit 2
[ "$HOME" = "${3:-$TMPDIR}" ] && [ "$HOME" != "$PWD" ] || exit 3
[ "$NO_COLOR" = 1 ] && [ "$LC_ALL" = C ] || exit 4
printf '  %s  \n' "$RUSTUP_TOOLCHAIN"
"#,
    );
    let environment = DoctorEnvironment {
        home: Some("/example/home".into()),
        probe_environment: vec![("RUSTUP_TOOLCHAIN".into(), "fixture".into())],
        ..DoctorEnvironment::default()
    };
    let runner = ProbeRunner::new(&root, &environment, None);
    for home in [environment.home.as_deref(), None] {
        let arguments = [
            root.to_str().unwrap(),
            bin.to_str().unwrap(),
            home.unwrap_or_default().to_str().unwrap(),
        ];
        assert_eq!(
            version_probe_stdout(&executable, &arguments, "version", home, &runner).unwrap(),
            "fixture"
        );
    }
}

#[test]
fn version_probe_cancellation_prevents_launch_and_failed_output_stays_private() {
    let repo = tempdir().unwrap();
    let executable = repo.path().join("version");
    write_test_executable(
        &executable,
        "#!/bin/sh\n: > started\necho 'unexpected stdout'\necho 'unexpected stderr' >&2\nexit 9\n",
    );
    let environment = DoctorEnvironment::default();
    let run = |cancellation| {
        let runner = ProbeRunner::new(repo.path(), &environment, cancellation);
        version_probe_stdout(&executable, &[], "version", None, &runner).unwrap_err()
    };
    assert_eq!(run(Some(&|| true)), "the version probe was cancelled");
    assert!(!repo.path().join("started").exists());
    assert_eq!(run(None), "version exited with status exit status: 9");
    assert!(repo.path().join("started").exists());
    fs::remove_file(&executable).unwrap();
    assert_eq!(run(None), "the version probe could not start");
}
