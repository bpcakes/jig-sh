use super::*;

#[cfg(unix)]
struct DependencyStateHarness {
    repo: PathBuf,
    fake_node: PathBuf,
    path: std::ffi::OsString,
    install_count: PathBuf,
    install_argv: PathBuf,
    install_env: PathBuf,
    lockfile: String,
    package_manager: String,
    artifact: String,
}

#[cfg(unix)]
impl DependencyStateHarness {
    fn run_mode(&self, mode: &str, fail_install: bool) {
        let output = std::process::Command::new("bash")
            .args(["scripts/check-webapps.sh", mode])
            .current_dir(&self.repo)
            .env("NODE", &self.fake_node)
            .env("PATH", &self.path)
            .env("INSTALL_COUNT", &self.install_count)
            .env("INSTALL_ARGV", &self.install_argv)
            .env("INSTALL_ENV", &self.install_env)
            .env("TEST_LOCKFILE", &self.lockfile)
            .env("TEST_PACKAGE_MANAGER", &self.package_manager)
            .env("TEST_ARTIFACT", &self.artifact)
            .env("FAIL_INSTALL", if fail_install { "1" } else { "0" })
            .env("NODE_ENV", "production")
            .env("NPM_CONFIG_OMIT", "dev optional peer")
            .env("NPM_CONFIG_INCLUDE", "prod")
            .env("NPM_CONFIG_PRODUCTION", "true")
            .env("NPM_CONFIG_OPTIONAL", "false")
            .env("NPM_CONFIG_ONLY", "production")
            .env("NPM_CONFIG_DEV", "false")
            .env("NPM_CONFIG_ALSO", "production")
            .env("Npm_Config_Bin_Links", "false")
            .env("npm_CONFIG_dry_run", "true")
            .env("NPM_CONFIG_PACKAGE_LOCK_ONLY", "true")
            .env("NPM_CONFIG_PACKAGE_LOCK", "false")
            .env("NPM_CONFIG_GLOBAL", "true")
            .env("NPM_CONFIG_WORKSPACE", "other")
            .env("NPM_CONFIG_WORKSPACES", "false")
            .env("NPM_CONFIG_INCLUDE_WORKSPACE_ROOT", "false")
            .env("NPM_CONFIG_PREFIX", "/hostile-prefix")
            .env("NPM_CONFIG_LOCATION", "global")
            .env("NPM_CONFIG_IF_PRESENT", "true")
            .env("NPM_CONFIG_CPU", "hostile-cpu")
            .env("NPM_CONFIG_OS", "hostile-os")
            .env("NPM_CONFIG_LIBC", "hostile-libc")
            .env("NPM_CONFIG_REGISTRY", "https://registry.example.invalid/")
            .env("npm_config_install_strategy", "nested")
            .env("NPM_CONFIG_LEGACY_PEER_DEPS", "true")
            .env("NPM_CONFIG_IGNORE_SCRIPTS", "true")
            .output()
            .unwrap();
        if fail_install {
            assert_output_failed(mode, &output);
        } else {
            assert_output_succeeded(mode, &output);
        }
    }

    fn ready(&self) -> bool {
        std::process::Command::new("bash")
            .args(["scripts/check-webapps.sh", "dependencies-ready", "apps/web"])
            .current_dir(&self.repo)
            .env("NODE", &self.fake_node)
            .env("PATH", &self.path)
            .status()
            .unwrap()
            .success()
    }

    fn assert_ready(&self, expected: bool, label: &str) {
        assert_eq!(self.ready(), expected, "unexpected readiness for {label}");
    }

    fn assert_install_count(&self, expected: usize) {
        assert_eq!(
            fs::read_to_string(&self.install_count).unwrap().trim(),
            expected.to_string()
        );
    }

    fn repair_after_failed_install(&self, expected_install_count: &mut usize) {
        self.run_mode("lint", true);
        *expected_install_count += 1;
        self.assert_install_count(*expected_install_count);
        self.run_mode("lint", false);
        *expected_install_count += 1;
        self.assert_install_count(*expected_install_count);
    }

    fn refresh_install(&self, expected_install_count: &mut usize) {
        self.run_mode("lint", false);
        *expected_install_count += 1;
        self.assert_install_count(*expected_install_count);
    }
}

#[cfg(unix)]
fn assert_initial_dependency_receipt(
    harness: &DependencyStateHarness,
    initial_lock: &str,
) -> usize {
    let install_lock = harness.repo.join(".agent/tmp/web-dependencies.lock");
    fs::create_dir_all(install_lock.parent().unwrap()).unwrap();
    fs::write(&install_lock, "999999999\n").unwrap();
    harness.run_mode("bootstrap", false);
    assert!(
        !install_lock.exists(),
        "stale dependency lock was not recovered"
    );
    assert_eq!(
        fs::read_to_string(harness.repo.join(&harness.lockfile)).unwrap(),
        initial_lock
    );
    harness.assert_ready(true, "initial receipt publication");

    let dependency_stamp = harness.repo.join(".agent/tmp/web-dependencies/root.sha256");
    let current_stamp = fs::read_to_string(&dependency_stamp).unwrap();
    assert!(
        current_stamp.starts_with("v5 "),
        "{} did not publish a v5 dependency receipt",
        harness.package_manager
    );
    fs::write(&dependency_stamp, current_stamp.replacen("v5 ", "v4 ", 1)).unwrap();
    harness.assert_ready(false, "stale v4 receipt");
    fs::write(&dependency_stamp, current_stamp).unwrap();
    harness.assert_ready(true, "expected ready state");
    harness.run_mode("lint", false);
    harness.assert_install_count(1);
    harness.assert_ready(true, "expected ready state");
    1
}

#[cfg(unix)]
fn assert_npm_install_contract(
    harness: &DependencyStateHarness,
    expected_install_count: &mut usize,
) {
    let npm_install_argv = format!(
        "{{operation}}\n--include=dev\n--include=optional\n--include=peer\n--bin-links=true\n--dry-run=false\n--package-lock-only=false\n--package-lock=true\n--global=false\n--location=project\n--prefix={}\n--cpu=test-cpu\n--os=test-platform\n--workspaces=true\n--include-workspace-root=true\n",
        harness.repo.canonicalize().unwrap().display()
    );
    assert_eq!(
        fs::read_to_string(&harness.install_argv).unwrap(),
        npm_install_argv.replace("{operation}", "install"),
        "npm bootstrap did not freeze install-shaping inputs"
    );
    let environment = fs::read_to_string(&harness.install_env).unwrap();
    assert_environment_contains_none(
        &environment,
        &[
            "NODE_ENV=",
            "NPM_CONFIG_OMIT=",
            "NPM_CONFIG_INCLUDE=",
            "NPM_CONFIG_PRODUCTION=",
            "NPM_CONFIG_OPTIONAL=",
            "NPM_CONFIG_ONLY=",
            "NPM_CONFIG_DEV=",
            "NPM_CONFIG_ALSO=",
            "Npm_Config_Bin_Links=",
            "npm_CONFIG_dry_run=",
            "NPM_CONFIG_PACKAGE_LOCK_ONLY=",
            "NPM_CONFIG_PACKAGE_LOCK=",
            "NPM_CONFIG_GLOBAL=",
            "NPM_CONFIG_WORKSPACE=",
            "NPM_CONFIG_WORKSPACES=",
            "NPM_CONFIG_INCLUDE_WORKSPACE_ROOT=",
            "NPM_CONFIG_PREFIX=",
            "NPM_CONFIG_LOCATION=",
            "NPM_CONFIG_IF_PRESENT=",
            "NPM_CONFIG_CPU=",
            "NPM_CONFIG_OS=",
            "NPM_CONFIG_LIBC=",
        ],
    );
    assert_environment_contains_all(
        &environment,
        &[
            "NPM_CONFIG_REGISTRY=https://registry.example.invalid/",
            "npm_config_install_strategy=nested",
            "NPM_CONFIG_LEGACY_PEER_DEPS=true",
            "NPM_CONFIG_IGNORE_SCRIPTS=true",
        ],
    );
    fs::write(
        harness.repo.join("package.json"),
        r#"{"private":true,"version":"2","workspaces":["apps/web"]}"#,
    )
    .unwrap();
    harness.run_mode("lint", false);
    *expected_install_count += 1;
    assert_eq!(
        fs::read_to_string(&harness.install_argv).unwrap(),
        npm_install_argv.replace("{operation}", "ci"),
        "npm frozen install did not freeze install-shaping inputs"
    );
    harness.assert_ready(true, "expected ready state");
}

#[cfg(unix)]
fn assert_yarn_linker_and_pnp_state(
    harness: &DependencyStateHarness,
    classic_pnp: bool,
    expected_install_count: &mut usize,
) {
    let opposite = if harness.artifact == "node_modules" {
        harness.repo.join(".pnp.cjs")
    } else {
        harness.repo.join("node_modules")
    };
    if harness.artifact == "node_modules" {
        fs::write(&opposite, "unexpected pnp loader\n").unwrap();
    } else {
        fs::create_dir_all(&opposite).unwrap();
    }
    harness.assert_ready(false, "two effective Yarn linkers");
    if opposite.is_dir() {
        fs::remove_dir_all(&opposite).unwrap();
    } else {
        fs::remove_file(&opposite).unwrap();
    }
    harness.assert_ready(true, "expected ready state");

    if harness.artifact == ".pnp.cjs" {
        fs::write(
            harness.repo.join(".yarn/cache/unrelated.zip"),
            "unrelated archive\n",
        )
        .unwrap();
        harness.assert_ready(true, "unrelated shared-cache addition");
        for companion in [
            ".pnp.data.json",
            ".yarn/cache/dependency.zip",
            ".yarn/install-state.gz",
        ] {
            fs::write(harness.repo.join(companion), "changed companion\n").unwrap();
            harness.assert_ready(false, companion);
            harness.refresh_install(expected_install_count);
        }
    }

    if classic_pnp {
        for flag in ["--install.pnp true", "--enable-pnp true"] {
            fs::write(
                harness.repo.join(".yarnrc"),
                format!("--install.pure-lockfile false\n{flag}\n"),
            )
            .unwrap();
            harness.assert_ready(false, "expected stale state");
            harness.refresh_install(expected_install_count);
            harness.assert_ready(true, flag);
        }
    }
}

#[cfg(unix)]
fn assert_shrinkwrap_authority(
    harness: &DependencyStateHarness,
    expected_install_count: &mut usize,
) {
    fs::write(harness.repo.join("package-lock.json"), "inactive-lock-v1\n").unwrap();
    harness.assert_ready(true, "added inactive package-lock");
    fs::write(harness.repo.join("package-lock.json"), "inactive-lock-v2\n").unwrap();
    harness.assert_ready(true, "changed inactive package-lock");
    fs::remove_file(harness.repo.join("npm-shrinkwrap.json")).unwrap();
    harness.assert_ready(false, "removed authoritative shrinkwrap");
    harness.refresh_install(expected_install_count);
    harness.assert_ready(true, "expected ready state");
}

#[cfg(unix)]
fn assert_yarn_input_changes(
    harness: &DependencyStateHarness,
    classic_pnp: bool,
    expected_install_count: &mut usize,
) {
    for runtime_file in [
        ".yarn/patches/dependency.patch",
        ".yarn/plugins/plugin.cjs",
        ".yarn/releases/yarn.cjs",
    ] {
        fs::write(harness.repo.join(runtime_file), "runtime-v2\n").unwrap();
        harness.repair_after_failed_install(expected_install_count);
    }
    for config_file in [".yarnrc", ".yarnrc.yml"] {
        let config = match (classic_pnp, harness.artifact.as_str(), config_file) {
            (true, _, ".yarnrc") => "--pnp true\n--install.pure-lockfile false\n",
            (_, "node_modules", ".yarnrc.yml") => {
                "nodeLinker: node-modules\nchecksumBehavior: reset\n"
            }
            _ => "config-v2\n",
        };
        fs::write(harness.repo.join(config_file), config).unwrap();
        harness.repair_after_failed_install(expected_install_count);
    }
}

#[cfg(unix)]
fn assert_common_dependency_state_changes(
    harness: &DependencyStateHarness,
    case_name: &str,
    expected_install_count: &mut usize,
) {
    use std::os::unix::fs::symlink;

    fs::write(harness.repo.join(".node-version"), "24.19.1\n").unwrap();
    harness.repair_after_failed_install(expected_install_count);
    fs::write(harness.repo.join(&harness.lockfile), "lock-v2\n").unwrap();
    harness.repair_after_failed_install(expected_install_count);

    let artifact_path = harness.repo.join(&harness.artifact);
    if artifact_path.is_dir() {
        fs::remove_dir_all(&artifact_path).unwrap();
        fs::create_dir_all(&artifact_path).unwrap();
    } else {
        fs::write(&artifact_path, "").unwrap();
    }
    harness.assert_ready(false, "replaced or truncated artifact");
    harness.refresh_install(expected_install_count);

    if harness.artifact != "node_modules" {
        fs::write(&artifact_path, "different nonempty loader\n").unwrap();
        harness.assert_ready(false, "changed nonempty PnP loader");
        harness.refresh_install(expected_install_count);
    }

    let symlink_target = harness
        .repo
        .join(format!("{case_name}-replacement-artifact"));
    if harness.artifact == "node_modules" {
        fs::remove_dir_all(&artifact_path).unwrap();
        fs::create_dir_all(&symlink_target).unwrap();
    } else {
        fs::remove_file(&artifact_path).unwrap();
        fs::write(&symlink_target, "linked loader\n").unwrap();
    }
    symlink(&symlink_target, &artifact_path).unwrap();
    harness.assert_ready(false, "symlinked dependency artifact");
    fs::remove_file(&artifact_path).unwrap();
    if symlink_target.is_dir() {
        fs::remove_dir_all(&symlink_target).unwrap();
    } else {
        fs::remove_file(&symlink_target).unwrap();
    }
    harness.refresh_install(expected_install_count);

    if harness.artifact == "node_modules" {
        assert_node_modules_receipt_cannot_mask_corruption(
            harness,
            &artifact_path,
            expected_install_count,
        );
    }
}

#[cfg(unix)]
fn assert_node_modules_receipt_cannot_mask_corruption(
    harness: &DependencyStateHarness,
    artifact_path: &Path,
    expected_install_count: &mut usize,
) {
    let installed_manifest = artifact_path.join("test-package/package.json");
    fs::write(&installed_manifest, "").unwrap();
    harness.assert_ready(false, "corrupt installed entries");
    harness.refresh_install(expected_install_count);

    let receipt_path = artifact_path.join(".jig-web-dependencies-v3");
    let copied_receipt = fs::read_to_string(&receipt_path).unwrap();
    fs::remove_dir_all(artifact_path).unwrap();
    fs::create_dir_all(artifact_path).unwrap();
    fs::write(
        artifact_path.join(".jig-web-dependencies-v3"),
        copied_receipt,
    )
    .unwrap();
    harness.assert_ready(false, "empty node_modules with copied receipt");
    harness.refresh_install(expected_install_count);
}

#[cfg(unix)]
#[test]
fn generated_web_checks_track_npm_package_lock_install_state() {
    generated_web_checks_track_lockfile_install_state(
        "npm",
        "npm",
        "package-lock.json",
        "node_modules",
        "lock-v1\n",
        false,
        None,
    );
}

#[cfg(unix)]
#[test]
fn generated_web_checks_track_npm_shrinkwrap_install_state() {
    generated_web_checks_track_lockfile_install_state(
        "npm-shrinkwrap",
        "npm",
        "npm-shrinkwrap.json",
        "node_modules",
        "shrinkwrap-v1\n",
        false,
        None,
    );
}

#[cfg(unix)]
#[test]
fn generated_web_checks_track_modern_yarn_pnp_install_state() {
    generated_web_checks_track_lockfile_install_state(
        "yarn-modern",
        "yarn",
        "yarn.lock",
        ".pnp.cjs",
        "__metadata:\n  version: 8\n",
        false,
        None,
    );
}

#[cfg(unix)]
#[test]
fn generated_web_checks_track_classic_yarn_pnp_install_state() {
    generated_web_checks_track_lockfile_install_state(
        "yarn-classic",
        "yarn",
        "yarn.lock",
        ".pnp.js",
        "# yarn lockfile v1\n",
        true,
        None,
    );
}

#[cfg(unix)]
#[test]
fn generated_web_checks_track_yarn_node_modules_install_state() {
    generated_web_checks_track_lockfile_install_state(
        "yarn-node-modules",
        "yarn",
        "yarn.lock",
        "node_modules",
        "__metadata:\n  version: 8\n",
        false,
        Some("nodeLinker: node-modules\n"),
    );
}

#[cfg(unix)]
fn generated_web_checks_track_lockfile_install_state(
    case_name: &str,
    package_manager: &str,
    lockfile: &str,
    artifact: &str,
    initial_lock: &str,
    classic_pnp: bool,
    yarn_config: Option<&str>,
) {
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;

    let _guard = lock_env();
    let temp = tempdir().unwrap();
    let template = materialize_template_worktree();

    let repo = temp.path().join(case_name);
    init_web_fixture(
        &repo,
        template.path(),
        format!("sentinel-{case_name}"),
        package_manager,
    );

    fs::create_dir_all(repo.join("apps/web")).unwrap();
    let package_json = r#"{"private":true,"workspaces":["apps/web"]}"#;
    fs::write(repo.join("package.json"), package_json).unwrap();
    fs::write(
        repo.join("apps/web/package.json"),
        r#"{"name":"web","scripts":{"lint":"true"}}"#,
    )
    .unwrap();
    fs::write(repo.join(".node-version"), "24.19.0\n").unwrap();
    fs::write(repo.join(lockfile), initial_lock).unwrap();
    if package_manager == "yarn" {
        fs::write(
            repo.join(".yarnrc"),
            if classic_pnp {
                "--install.pure-lockfile false\n--pnp true\n"
            } else {
                "--install.pure-lockfile false\n"
            },
        )
        .unwrap();
        if let Some(config) = yarn_config {
            fs::write(repo.join(".yarnrc.yml"), config).unwrap();
        }
        for runtime_file in [
            ".yarn/patches/dependency.patch",
            ".yarn/plugins/plugin.cjs",
            ".yarn/releases/yarn.cjs",
        ] {
            let path = repo.join(runtime_file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "runtime-v1\n").unwrap();
        }
    }

    let fake_bin = repo.join("fake-bin");
    fs::create_dir_all(&fake_bin).unwrap();
    let fake_node = fake_bin.join("node");
    let metadata = r#"# Metadata queries describe this fixed fixture. Do not feed their directory
# arguments through the fingerprint fallback, which would hash the whole repo
# on every Yarn identity lookup. Input and artifact changes are hashed below.
case "${JIG_WEB_NODE_HELPER:-}" in
  workspace_metadata)
    case "${3:-}" in
      contains) [ "${4:-}" = apps/web ] ;;
      manifests) printf '%s\n' apps/web/package.json ;;
      *) exit 2 ;;
    esac
    exit $?
    ;;
  yarn_package_manager_spec_for_scope)
    printf '%s\n' yarn@4.17.1
    exit 0
    ;;
  yarn_runtime_identity)
    printf '%s\n' fixture-yarn-runtime
    exit 0
    ;;
esac
"#;
    let managed_npm = r#"if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-managed-npm" ]; then
  launcher_operation="$3"
  app_dir="$4"
  operation_argument="$5"
  cd "$app_dir"
  case "$launcher_operation" in
    install)
      case "$operation_argument" in
        frozen) operation=ci ;;
        bootstrap) operation=install ;;
        *) exit 2 ;;
      esac
      unset NODE_ENV NPM_CONFIG_OMIT NPM_CONFIG_INCLUDE NPM_CONFIG_PRODUCTION NPM_CONFIG_OPTIONAL
      unset NPM_CONFIG_ONLY NPM_CONFIG_DEV NPM_CONFIG_ALSO
      unset Npm_Config_Bin_Links npm_CONFIG_dry_run NPM_CONFIG_PACKAGE_LOCK_ONLY
      unset NPM_CONFIG_PACKAGE_LOCK NPM_CONFIG_GLOBAL NPM_CONFIG_WORKSPACE NPM_CONFIG_WORKSPACES
      unset NPM_CONFIG_INCLUDE_WORKSPACE_ROOT NPM_CONFIG_PREFIX NPM_CONFIG_LOCATION NPM_CONFIG_IF_PRESENT
      unset NPM_CONFIG_CPU NPM_CONFIG_OS NPM_CONFIG_LIBC
      set -- npm "$operation" \
        --include=dev --include=optional --include=peer \
        --bin-links=true --dry-run=false --package-lock-only=false \
        --package-lock=true --global=false --location=project \
        "--prefix=$(pwd -P)" --cpu=test-cpu --os=test-platform
      if [ "$app_dir" = "." ]; then
        set -- "$@" --workspaces=true --include-workspace-root=true
      else
        set -- "$@" --workspaces=false
      fi
      exec "$@"
      ;;
    run-script)
      unset NPM_CONFIG_OMIT NPM_CONFIG_INCLUDE NPM_CONFIG_PRODUCTION NPM_CONFIG_OPTIONAL
      unset NPM_CONFIG_ONLY NPM_CONFIG_DEV NPM_CONFIG_ALSO
      unset NPM_CONFIG_GLOBAL NPM_CONFIG_WORKSPACE NPM_CONFIG_WORKSPACES
      unset NPM_CONFIG_INCLUDE_WORKSPACE_ROOT NPM_CONFIG_PREFIX NPM_CONFIG_LOCATION NPM_CONFIG_IF_PRESENT
      exec npm --prefix=. --workspace=. --workspaces=true --include-workspace-root=true \
        --global=false --location=project --if-present=false \
        --include=dev --include=optional --include=peer run "$operation_argument"
      ;;
    *) exit 2 ;;
  esac
fi
"#;
    node_fixture::write(
        &fake_node,
        &[
            metadata,
            node_fixture::PROCESS_PROBE,
            managed_npm,
            node_fixture::YARN_LOCKFILE,
            node_fixture::YARN_INSTALL,
        ],
    );

    let fake_manager = fake_bin.join(package_manager);
    fs::write(
            &fake_manager,
            r#"#!/bin/sh
set -eu
case "${1:-}" in
  --version)
    case "$(basename "$0")" in
      pnpm) printf '%s\n' '10.12.1' ;;
      yarn) printf '%s\n' '4.17.1' ;;
      *) exit 2 ;;
    esac
    ;;
  config)
    [ "$(basename "$0")" = pnpm ] && [ "${2:-}" = list ] && [ "${3:-}" = --json ] || exit 2
    printf '%s\n' '{"sharedWorkspaceLockfile":true,"enableGlobalVirtualStore":false}'
    ;;
  pkg)
    [ "$(basename "$0")" = pnpm ] && [ "${NPM_CONFIG_IGNORE_PNPMFILE:-}" = true ] && [ "${PNPM_CONFIG_IGNORE_PNPMFILE:-}" = true ] && [ -z "${npm_config_ignore_pnpmfile+x}" ] && [ -z "${pnpm_config_ignore_pnpmfile+x}" ] || exit 2
    printf '%s\n' '{}'
    ;;
  ci|install)
    printf '%s\n' "$@" > "$INSTALL_ARGV"
    if [ "$(basename "$0")" = npm ]; then env | LC_ALL=C sort > "$INSTALL_ENV"; fi
    count=0
    if [ -f "$INSTALL_COUNT" ]; then count="$(cat "$INSTALL_COUNT")"; fi
    count=$((count + 1))
    printf '%s\n' "$count" > "$INSTALL_COUNT"
    if [ "${FAIL_INSTALL:-0}" = "1" ]; then exit 9; fi
    if [ ! -f "$TEST_LOCKFILE" ] && { [ "$1" != ci ] || [ "$(basename "$0")" != npm ]; }; then
      printf '%s\n' "lock-v1" > "$TEST_LOCKFILE"
    fi
    if [ "$TEST_ARTIFACT" = "node_modules" ]; then
      mkdir -p node_modules/test-package
      printf '%s\n' '{"name":"test-package"}' > node_modules/test-package/package.json
    elif [ "$TEST_PACKAGE_MANAGER" = "yarn" ]; then
      if [ "$TEST_ARTIFACT" = ".pnp.cjs" ]; then
        printf '%s\n' 'generated pnp loader using .pnp.data.json' > "$TEST_ARTIFACT"
        printf '%s\n' '{"dependencyTreeRoots":[]}' > .pnp.data.json
        mkdir -p .yarn/cache
        printf '%s\n' archive > .yarn/cache/dependency.zip
        printf '%s\n' state > .yarn/install-state.gz
      else
        printf '%s\n' 'generated pnp loader' > "$TEST_ARTIFACT"
      fi
    else
      exit 3
    fi
    ;;
  --prefix=.)
    [ "$#" -eq 12 ]
    [ "$2" = --workspace=. ]
    [ "$3" = --workspaces=true ]
    [ "$4" = --include-workspace-root=true ]
    [ "$5" = --global=false ]
    [ "$6" = --location=project ]
    [ "$7" = --if-present=false ]
    [ "$8" = --include=dev ]
    [ "$9" = --include=optional ]
    [ "${10}" = --include=peer ]
    [ "${11}" = run ]
    [ "${12}" = lint ]
    ;;
  run) ;;
  *) exit 2 ;;
esac
"#,
        )
        .unwrap();
    fs::set_permissions(&fake_manager, fs::Permissions::from_mode(0o755)).unwrap();

    let install_count = repo.join("install-count");
    let install_argv = repo.join("install-argv");
    let install_env = repo.join("install-env");
    let mut path = OsString::from(fake_bin.as_os_str());
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    let harness = DependencyStateHarness {
        repo,
        fake_node,
        path,
        install_count,
        install_argv,
        install_env,
        lockfile: lockfile.to_owned(),
        package_manager: package_manager.to_owned(),
        artifact: artifact.to_owned(),
    };

    let mut expected_install_count = assert_initial_dependency_receipt(&harness, initial_lock);
    if package_manager == "npm" {
        assert_npm_install_contract(&harness, &mut expected_install_count);
    }
    if package_manager == "yarn" {
        assert_yarn_linker_and_pnp_state(&harness, classic_pnp, &mut expected_install_count);
    }
    if lockfile == "npm-shrinkwrap.json" {
        assert_shrinkwrap_authority(&harness, &mut expected_install_count);
    }
    if package_manager == "yarn" {
        assert_yarn_input_changes(&harness, classic_pnp, &mut expected_install_count);
    }
    assert_common_dependency_state_changes(&harness, case_name, &mut expected_install_count);
}
