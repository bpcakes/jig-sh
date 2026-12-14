//! Node replacements for the generated dependency checker. Each test chooses
//! the probes it models before the fallback fingerprints files and directories.

use std::path::Path;

use super::write_executable_test_script;

pub(super) fn write(path: &Path, probes: &[&str]) {
    let mut script = String::from("#!/bin/sh\n");
    for probe in probes {
        script.push_str(probe);
    }
    script.push_str(FINGERPRINTS);
    write_executable_test_script(path, &script);
}

pub(super) const PROCESS_PROBE: &str = r#"if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-process-probe" ]; then
  if kill -0 "$3" 2>/dev/null; then printf '%s\n' live; else printf '%s\n' stale; fi
  exit 0
fi
"#;

pub(super) const STANDALONE_WORKSPACE: &str = r#"if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-workspace-metadata" ]; then
  [ "${3:-}" != "contains" ]
  exit $?
fi
"#;

pub(super) const YARN_LOCKFILE: &str = r#"if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-yarn-lockfile-kind" ]; then
  lockfile="${3:-}"
  [ -n "$lockfile" ] && [ -f "$lockfile" ] && [ ! -L "$lockfile" ] || exit 1
  if tr -d '\r' < "$lockfile" | grep -Eq '^# yarn lockfile v1$'; then
    printf '%s\n' classic
  else
    printf '%s\n' berry
  fi
  exit 0
fi
if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-yarn-authority-preflight" ]; then
  exit 0
fi
if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-yarn-classic-config" ]; then
  printf '%s\n' 'classic:dGVzdA=='
  exit 0
fi
if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-yarn-classic-pnp-proof" ]; then
  [ -s "$4" ] || exit 1
  cksum "$4" | awk '{print $1}'
  exit 0
fi
"#;

pub(super) const YARN_INSTALL: &str = r#"if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-yarn-classic-manifest" ]; then
  manifest="$3"
  if tr '\n' ' ' < "$manifest" | grep -Eq '"installConfig"[[:space:]]*:[[:space:]]*\{[^}]*"pnp"[[:space:]]*:[[:space:]]*true'; then
    printf '%s\n' true
    exit 0
  fi
  exit 1
fi
if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-yarn-berry-config" ]; then
  linker=pnp
  if [ -f .yarnrc.yml ] && grep -Eq '^[[:space:]]*nodeLinker[[:space:]]*:[[:space:]]*(node-modules|pnpm)' .yarnrc.yml; then
    linker=node-modules
  fi
  config="{\"nodeLinker\":\"$linker\",\"cacheFolder\":\"$(pwd)/.yarn/cache\",\"installStatePath\":\"$(pwd)/.yarn/install-state.gz\",\"pnpUnpluggedFolder\":\"$(pwd)/.yarn/unplugged\",\"pnpEnableInlining\":false,\"pnpEnableEsmLoader\":false}"
  printf '%s' "$config" | base64 | tr -d '\n'
  printf '\n'
  exit 0
fi
if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-yarn-config-value" ]; then
  config="$(printf '%s' "$3" | base64 --decode 2>/dev/null || printf '%s' "$3" | base64 -D)"
  case "$4" in
    nodeLinker) printf '%s\n' "$config" | sed -n 's/.*"nodeLinker":"\([^"]*\)".*/\1/p' ;;
    *) exit 1 ;;
  esac
  exit 0
fi
if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-yarn-pnp-proof" ]; then
  scope="$3"
  for required in "$4" "$scope/.pnp.data.json" "$scope/.yarn/install-state.gz" "$scope/.yarn/cache/dependency.zip"; do
    [ -s "$required" ] && [ ! -L "$required" ] || exit 1
    cksum "$required"
  done | cksum | awk '{print $1}'
  exit 0
fi
"#;

const FINGERPRINTS: &str = r#"if [ "${1:-}" = "-" ] && [ "${2:-}" = "--jig-node-modules-proof" ]; then
  root="$3/node_modules"
  entries="$(find "$root" -mindepth 1 \( -type f -o -type l \) ! -name '.jig-web-dependencies-v3' ! -name '.jig-web-dependencies-v3.tmp.*' ! -path "$root/.cache/*" ! -path "$root/.vite/*" ! -path "$root/.tmp/*" ! -name '.DS_Store' -print | LC_ALL=C sort)"
  [ -n "$entries" ] || exit 1
  printf '%s\n' "$entries" | while IFS= read -r entry; do
    relative="${entry#"$root"/}"
    if [ -L "$entry" ]; then
      printf 'link %s %s\n' "$relative" "$(readlink "$entry")"
    else
      printf 'file %s %s\n' "$relative" "$(wc -c < "$entry" | tr -d ' ')"
      [ "${entry##*/}" != "package.json" ] || cksum "$entry"
    fi
  done | cksum | awk '{print $1}'
  exit 0
fi
if [ "${1:-}" = "-" ]; then
  shift
  for file in "$@"; do
    if [ -f "$file" ]; then cksum "$file"; fi
    if [ -d "$file" ]; then
      find "$file" -type f -print | LC_ALL=C sort | while IFS= read -r nested; do
        printf '%s\n' "$nested"
        cksum "$nested"
      done
    fi
  done | cksum | awk '{print $1}'
fi
exit 0
"#;
