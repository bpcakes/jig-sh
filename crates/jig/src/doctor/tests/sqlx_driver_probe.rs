#[cfg(unix)]
use std::env;
#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::path::Path;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::process::{Command, Stdio};
#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use tempfile::tempdir;
#[cfg(unix)]
use wait_timeout::ChildExt;

#[cfg(any(target_os = "linux", target_os = "macos"))]
use super::support::owned_test_descendant_script;
#[cfg(unix)]
use super::support::write_test_executable;
#[cfg(unix)]
use crate::doctor::environment::DoctorEnvironment;
#[cfg(unix)]
use crate::doctor::probe::ProbeRunner;
use crate::doctor::sqlx_driver::SqlxDriver;
use crate::doctor::sqlx_driver_probe::{SqlxDriverProbe, classify_sqlx_driver_probe};
#[cfg(unix)]
use crate::doctor::sqlx_driver_probe::{SqlxProbeStyle, probe_sqlx_driver};
#[cfg(unix)]
use crate::signal_supervision::SignalSession;
#[cfg(unix)]
use crate::signal_supervision::session::finish_signal_session;
#[cfg(unix)]
use crate::test_env::{EnvVarGuard, lock_env};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use crate::test_process::{assert_test_process_stopped, read_test_process_identity};

#[test]
fn sqlx_driver_probe_classifies_supported_and_missing_drivers() {
    assert_eq!(
        classify_sqlx_driver_probe(SqlxDriver::Sqlite, true, "", ""),
        SqlxDriverProbe::Compatible
    );
    assert_eq!(
        classify_sqlx_driver_probe(
            SqlxDriver::Postgres,
            false,
            "error: unknown value \"jig-doctor-invalid\" for `ssl_mode`",
            ""
        ),
        SqlxDriverProbe::Compatible
    );
    assert_eq!(
        classify_sqlx_driver_probe(
            SqlxDriver::Postgres,
            false,
            "error: invalid value 'jig-doctor-invalid' for sslmode",
            ""
        ),
        SqlxDriverProbe::Compatible
    );
    assert_eq!(
        classify_sqlx_driver_probe(
            SqlxDriver::Sqlite,
            false,
            "",
            "error: error with configuration: no driver found for URL scheme \"sqlite\""
        ),
        SqlxDriverProbe::Incompatible
    );
    assert!(matches!(
        classify_sqlx_driver_probe(SqlxDriver::Sqlite, false, "error: unexpected argument", ""),
        SqlxDriverProbe::Indeterminate(_)
    ));
    for (stdout, stderr) in [
        ("error: invalid value for ssl_mode", ""),
        ("error: invalid value 'jig-doctor-invalid'", ""),
        ("jig-doctor-invalid", "error: invalid value for ssl_mode"),
    ] {
        assert!(matches!(
            classify_sqlx_driver_probe(SqlxDriver::Postgres, false, stdout, stderr,),
            SqlxDriverProbe::Indeterminate(_)
        ));
    }
}
#[cfg(unix)]
#[test]
fn sqlx_driver_probe_invokes_shim_safely_and_times_out() {
    let _env = lock_env();
    let _secret = EnvVarGuard::set("JIG_DOCTOR_TEST_SECRET", "must-not-be-inherited");
    let _database_url = EnvVarGuard::set("DATABASE_URL", "postgres://must-not-be-inherited");
    let temp = tempdir().unwrap();
    let environment = DoctorEnvironment::default();
    let probe =
        |timeout| ProbeRunner::new(Path::new("/"), &environment, None).with_timeout(timeout);
    let short_probe = probe(Duration::from_secs(1));
    let supported = temp.path().join("cargo-sqlx-supported");
    write_test_executable(
        &supported,
        "#!/bin/sh\n[ -z \"${JIG_DOCTOR_TEST_SECRET+x}\" ] || exit 8\n[ -z \"${DATABASE_URL+x}\" ] || exit 8\n[ \"$HOME\" = \"$TMPDIR\" ] || exit 8\n[ \"$HOME\" = \"$TMP\" ] || exit 8\n[ \"$HOME\" = \"$TEMP\" ] || exit 8\n[ \"$LC_ALL\" = C ] || exit 8\n[ \"$NO_COLOR\" = 1 ] || exit 8\n[ \"$1\" = sqlx ] || exit 9\nprintf '%s\\n' 'error: unknown value \"jig-doctor-invalid\" for ssl_mode'\nexit 1\n",
    );
    assert_eq!(
        probe_sqlx_driver(
            &supported,
            SqlxProbeStyle::CargoSubcommand,
            SqlxDriver::Postgres,
            &short_probe,
        ),
        SqlxDriverProbe::Compatible
    );

    let direct = temp.path().join("sqlx-supported");
    write_test_executable(
        &direct,
        r#"#!/bin/sh
[ "$1" = migrate ] && [ "$2" = info ] && [ "$3" = --source ] || exit 9
[ "$4" = "$HOME/migrations" ] && [ -d "$4" ] && [ . -ef "$HOME" ] || exit 10
[ "$5" = --no-dotenv ] && [ "$6" = --database-url ] && [ "$7" = sqlite::memory: ] || exit 11
"#,
    );
    assert_eq!(
        probe_sqlx_driver(
            &direct,
            SqlxProbeStyle::Direct,
            SqlxDriver::Sqlite,
            &short_probe,
        ),
        SqlxDriverProbe::Compatible
    );

    let repo = tempdir().unwrap();
    let tools = tempdir().unwrap();
    let unrelated = tempdir().unwrap();
    let tools = fs::canonicalize(tools.path()).unwrap();
    let path_limited = tools.join("sqlx-path-limited");
    write_test_executable(
        &path_limited,
        &format!(
            "#!/bin/sh\n[ \"$PATH\" = '{}' ] || exit 8\nexit 0\n",
            tools.display()
        ),
    );
    let broad_path = env::join_paths([tools.as_path(), unrelated.path()]).unwrap();
    let broad_environment = DoctorEnvironment {
        search_path: Some(broad_path),
        ..DoctorEnvironment::default()
    };
    assert_eq!(
        probe_sqlx_driver(
            &path_limited,
            SqlxProbeStyle::Direct,
            SqlxDriver::Sqlite,
            &ProbeRunner::new(repo.path(), &broad_environment, None)
                .with_timeout(Duration::from_secs(1)),
        ),
        SqlxDriverProbe::Compatible
    );

    let hanging = temp.path().join("cargo-sqlx-hanging");
    write_test_executable(&hanging, "#!/bin/sh\nwhile :; do :; done\n");
    assert!(matches!(
        probe_sqlx_driver(
            &hanging,
            SqlxProbeStyle::CargoSubcommand,
            SqlxDriver::Sqlite,
            &probe(Duration::from_millis(20))
        ),
        SqlxDriverProbe::Indeterminate(reason) if reason == "the driver probe timed out"
    ));

    let noisy = temp.path().join("cargo-sqlx-noisy");
    write_test_executable(
        &noisy,
        "#!/bin/sh\ni=0\nwhile [ \"$i\" -lt 5000 ]; do printf '0123456789abcdef0123456789abcdef' >&2; i=$((i + 1)); done\nexit 0\n",
    );
    let noisy_probe = probe_sqlx_driver(
        &noisy,
        SqlxProbeStyle::CargoSubcommand,
        SqlxDriver::Sqlite,
        &probe(Duration::from_secs(2)),
    );
    assert!(
        matches!(
            &noisy_probe,
            SqlxDriverProbe::Indeterminate(reason) if reason == "the driver probe output exceeded the diagnostic capture limit"
        ),
        "unexpected noisy probe result: {noisy_probe:?}"
    );
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn sqlx_driver_probe_reaps_descendants_on_completion_and_timeout() {
    let temp = tempdir().unwrap();

    // A newly written executable can take longer to start than the timeout
    // under test. Exercise both paths through the same SQLx fixture.
    let executable = temp.path().join("sqlx");
    let marker = temp.path().join("descendant");
    write_test_executable(
        &executable,
        &owned_test_descendant_script(
            &marker,
            r#"if [ "$JIG_TEST_SQLX_MODE" = hang ]; then while :; do :; done; fi"#,
        ),
    );
    let probe = |mode: &str, timeout| {
        let environment = DoctorEnvironment {
            probe_environment: vec![("JIG_TEST_SQLX_MODE".into(), mode.into())],
            ..DoctorEnvironment::default()
        };
        let result = probe_sqlx_driver(
            &executable,
            SqlxProbeStyle::Direct,
            SqlxDriver::Sqlite,
            &ProbeRunner::new(Path::new("/"), &environment, None).with_timeout(timeout),
        );
        let descendant = read_test_process_identity(&marker);
        assert_test_process_stopped(&descendant);
        // The next invocation must publish its own PID and start token.
        fs::remove_file(&marker).unwrap();
        result
    };

    assert_eq!(
        probe("complete", Duration::from_secs(2)),
        SqlxDriverProbe::Compatible
    );
    let timeout_probe = probe("hang", Duration::from_millis(300));
    assert!(
        matches!(
            &timeout_probe,
            SqlxDriverProbe::Indeterminate(reason) if reason == "the driver probe timed out"
        ),
        "unexpected timeout probe result: {timeout_probe:?}"
    );
}
#[cfg(unix)]
// The scoped signal session must remain active until the explicit finish path
// restores handlers and re-delivers any recorded signal.
#[allow(clippy::significant_drop_tightening)]
#[test]
fn sqlx_driver_probe_sigint_helper() {
    let Some(executable) = std::env::var_os("JIG_SQLX_PROBE_SIGINT_HELPER") else {
        return;
    };
    let signal_session = SignalSession::start().unwrap();
    let cancelled = || signal_session.cancelled();
    let result = probe_sqlx_driver(
        Path::new(&executable),
        SqlxProbeStyle::Direct,
        SqlxDriver::Sqlite,
        &ProbeRunner::new(
            Path::new("/"),
            &DoctorEnvironment::default(),
            Some(&cancelled),
        )
        .with_timeout(Duration::from_secs(30)),
    );
    let _ = finish_signal_session(signal_session);
    panic!("SIGINT was not re-delivered after probe cleanup: {result:?}");
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn sqlx_driver_probe_sigint_reaps_descendants_before_redelivery() {
    use std::os::unix::process::ExitStatusExt;

    let temp = tempdir().unwrap();
    let descendant_marker = temp.path().join("probe-descendant");
    let probe = temp.path().join("sqlx-sigint-tree");
    write_test_executable(
        &probe,
        &owned_test_descendant_script(&descendant_marker, "while :; do :; done"),
    );
    let mut helper = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "doctor::tests::sqlx_driver_probe::sqlx_driver_probe_sigint_helper",
            "--nocapture",
        ])
        .env("JIG_SQLX_PROBE_SIGINT_HELPER", &probe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    let descendant = read_test_process_identity(&descendant_marker);
    // SAFETY: the test owns this live helper PID and sends a standard
    // termination signal solely to that subprocess.
    assert_eq!(
        unsafe { libc::kill(helper.id() as libc::pid_t, libc::SIGINT) },
        0
    );
    let status = helper
        .wait_timeout(Duration::from_secs(3))
        .unwrap()
        .expect("SIGINT helper did not terminate after probe cleanup");
    assert_eq!(status.signal(), Some(libc::SIGINT));
    assert_test_process_stopped(&descendant);
}
