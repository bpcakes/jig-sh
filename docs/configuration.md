# `.jig.toml` Configuration

This file is the supported configuration surface for downstream repos and must be committed alongside the generated template output.

> Jig supports Linux and macOS hosts. See [Platform Support](platform-support.md).

`.jig.toml` is also the native renderer answers file.

After changing values in `.jig.toml`, re-render with:

```sh
jig update --recopy
```

To move onto a newer version of the template while keeping the stored answers, run:

```sh
jig update
```

For remote template sources, plain `jig update` advances to the remote default branch unless `--vcs-ref` is provided. `jig update --recopy` re-renders from the stored `_commit`. Clone operations preserve a narrow set of caller-owned Git transport and authentication settings, including explicit SSH, CA, SSL, and proxy controls; repository, object, index, work-tree, command-config, replacement, namespace, quarantine, and trace redirections are scrubbed. Git operations against the prepared checkout use the stricter repository-isolated environment.

The file contains both public settings and the private `_src_path` / `_commit` fields that `jig update` uses to resolve future renders. Repos rendered from local committed template checkouts may also store `_template_mode` and `_template_local_path`. A relative filesystem `_src_path` is resolved from the generated repository root, regardless of the caller's working directory. For ordinary direct `jig` invocations, `JIG_REPO_ROOT` remains an explicit repository override. A generated `scripts/jig` invocation instead passes its own canonical root through the validated launcher handoff; that root is authoritative over an inherited `JIG_REPO_ROOT` for the entire process, including worker threads. Remote runtime installation uses the immutable hexadecimal `_commit`; a missing or invalid revision fails closed instead of silently following the remote default branch. `JIG_INSTALL_ALLOW_UNPINNED_REMOTE=1` is the explicit, warned escape hatch for recovering a repo whose remote source metadata predates that pin. The separately acknowledged embedded-source fallback already warns about and authorizes its default-branch install. A compatible cache from either deliberately mutable source can be replaced with `JIG_INSTALL_REFRESH=1 scripts/jig <command>` or `scripts/install-jig.sh --refresh --profile runtime`; refresh-only resolution fails instead of returning the old cache. Contract-v4-and-later launchers no longer select older product-version-keyed directories such as `.git/jig-tools/0.2.0-runtime`; `doctor` reports them as an optional cleanup advisory, and they may be removed manually after every pre-v4 launcher has been migrated.

`jig update` refuses to overwrite or remove changed template-managed files unless `--force` is passed.

`.agent/jig-managed-paths.json` is the deletion-authority boundary for adopt and full update. It contains a strict, sorted list of the current active template-owned paths and lists itself. A missing manifest authorizes no cleanup and blocks full `jig update`; run `jig adopt . --write` with the current footprint to establish it. A full update adopts the selected template's contract epoch and renders the manifest and launcher for that epoch together. The narrow `jig update <repo> --launcher-only --force` migration may repair only `scripts/jig` and `scripts/install-jig.sh` without a manifest when both existing files match recognizable generated Jig signatures; it never creates ownership metadata or retires paths. The repair requires a non-empty `_src_path`, preserves the repository's supported contract epoch in the launcher, and atomically seeds the currently running, compatibility-proven Jig binary into the managed runtime cache; if seeding fails, both published scripts are restored. Repair always renders the two scripts from the running binary's embedded templates. When `.jig.toml` records another template source, the command warns that source-specific launcher customizations will be replaced until the next full update. This seed is a migration bridge: legacy `_commit` or product-tag metadata may point to a runtime that predates compatibility probes, so `doctor` reports the optional full migration to the current contract while the proven seed is available. A full-to-minimal transition from an older manifest-less harness must establish full ownership first. Invalid, traversal-bearing, duplicate, unsorted, non-regular, or symlinked manifests fail closed even under `--force`.

The rendered `.jig/file-budget.toml` is different from those managed paths: it
is seeded only when missing and is never entered in the managed-path manifest.
An existing regular policy is preserved byte for byte during adopt and update;
a symlink or other non-regular entry fails closed. The generated
`repo:file-budget` action, alias, and default-profile membership are ordinary
authored repository-model choices after the initial render. Recopy preserves
their replacement or removal. Only an exact historical generated Rust LOC
action is compatibility-upgraded to the native action; a customized action or
Bash checker is treated as authored state.

Mutating adoption and full update require a Git worktree and publish through a
durable repository transaction stored below Git's resolved `jig` metadata
path. The journal records verified preimages, staged payloads, ordered progress,
and the commit decision. A later invocation rolls back an interrupted
uncommitted transaction or finishes cleanup for a committed one before doing
new work. If a path was changed by another writer, recovery does not overwrite
those bytes: it stops, preserves the foreign version and a recovery bundle, and
reports manual recovery guidance.

Launcher-only repair resolves Bash, Python 3, and its standard POSIX helper
commands only from root-owned, non-writable PATH entries; root-owned sticky
ancestors such as the Nix store are accepted. This prevents a writable ambient
PATH from substituting the recovery interpreter or copy/hash tools. Ensure the
required tools are installed in a system-managed location; a seed failure
prints the restricted PATH that was searched.

Root `AGENTS.md` is block-managed instead of file-managed. If the file already exists, `jig adopt` and `jig update` preserve user-authored content and insert or replace only the section between `<!-- BEGIN JIG MANAGED BLOCK -->` and `<!-- END JIG MANAGED BLOCK -->`. Edits inside that managed block are template-owned and may be replaced without `--force`; keep repo-specific guidance outside the markers.

Release builds of `jig init` and `jig adopt` default to the official `jig-sh` template source at `https://github.com/bpcakes/jig-sh.git`, pinned internally to that release's template tag. Pass `--template` when using a local checkout, fork, or private template. Unreleased or dirty local builds use templates embedded in the binary when `--template` is omitted, or an explicit `--vcs-ref` when you intentionally want remote template code. Embedded renders store `_src_path = "embedded:jig-sh"`; generated launchers reuse managed cached binaries that prove contract/profile compatibility. Set `JIG_INSTALL_ALLOW_PATH_BINARY=1` to explicitly allow reuse from `PATH`; the chosen absolute path is reported on stderr. If none exists, `JIG_INSTALL_ALLOW_EMBEDDED_SOURCE_FALLBACK=1` explicitly permits a non-reproducible install from the current default branch of `template_source_url` or the official source, followed by the same compatibility probe.

For scaffolded init, Jig validates the complete planned managed/scaffold output set before mutating the destination. Existing or broken symlinks in an output leaf or ancestor are always rejected; `--force` authorizes replacement of ordinary files only. Every output component must be valid Unicode; ASCII-case aliases and file/descendant collisions are rejected during init, adopt, and update. Output-collision validation is sorted and bounded rather than pairwise, so large explicit templates retain those guarantees without quadratic preflight work. Files are staged beside their verified destination and published atomically, and the post-scaffold agent-map refresh uses the same boundary.

Scaffold outputs are whole-file, project-owned artifacts. For Rust presets this includes `Cargo.toml`, member manifests and source, and root `clippy.toml`. Re-running `jig init` against differing ordinary files fails before publication; `--force` explicitly authorizes their complete replacement and reports them as modified. Use `jig adopt` when Cargo or Clippy authority already exists and must be preserved.

Init destinations may be absolute, a normal relative path, or exactly `.`; parent-relative components are rejected before wizard/vault interaction and again at the library mutation boundary. Jig resolves the deepest existing destination ancestor before work begins. A wholly missing destination is rendered and Git-initialized in a private same-filesystem tree, then its top missing component is published with one atomic no-replace rename. An existing destination retains its filesystem identity for the transaction; overwritten entries are quarantined before replacement, and committed file identities and content signatures—not later path observations—define Jig-owned output.

Transactional `jig init` publication is supported on Linux and macOS. Some publication primitives remain implemented for unsupported targets, but they are not part of Jig's compatibility contract. Targets without the required primitives reject init before prompts, vault interaction, template resolution, or destination mutation instead of rendering work that cannot be published safely.

If a later template, scaffold, agent-map, or Git step fails in an existing destination, rollback first quarantines the current entry, restores a retained preimage only when the quarantined entry is the exact Jig generation, and publishes every restoration without replacing a concurrent path. Concurrent or foreign content and any contended recovery artifacts are preserved, and an incomplete rollback is reported with the original failure. Git metadata is likewise built privately, initialized and validated with explicit work-tree/metadata paths under a repository-redirection-scrubbed environment, and only then published without replacement.

Existing-destination init preflights its retained file-descriptor budget before it acquires snapshots. Each planned leaf is charged for a possible preimage plus its first Jig generation, repeated publications such as the post-scaffold `agent-map.md` refresh are counted explicitly, and directory identities, per-parent write staging, and transient cleanup headroom are added separately. The generation cap includes repeats. This conservative model permits the default existing-empty scaffold under macOS's ordinary soft limit of 256 while continuing to assume a currently missing path can appear concurrently before its snapshot.

## Rust-only Init Presets

`rust-library` and `rust-cli` are the two public presets for new Rust repositories that do not need an application stack. Use `jig init` for a new destination; use `jig adopt .` when Rust source and Cargo authority already exist. There is no public `rust-workspace` preset.

Both presets create a Rust 2024 virtual workspace using Jig's Rust 1.100 baseline. The only initial member is `crates/<repo>`: `rust-library` renders `src/lib.rs`, while `rust-cli` renders `src/main.rs` and an explicit `[[bin]]` target. The package starts with `publish = false` and no license metadata. Neither shape enables a database, SQLx, schema tooling, application contracts, a frontend, an API, a dev app, a release workflow, or an extra crate layer. The CLI seed is std-only and leaves argument parsing and logging to the project.

In strict `--no-input` mode, naming either preset is a complete project shape. Rust-only answer input may still supply ordinary full-harness settings such as repository identity, default branch, CI runner, vault, status, execution, agent-tooling, and proxy settings. The generated crate root is fixed at `crates`; false/empty compatibility values and Rust check/bootstrap command overrides are accepted, and `web_package_manager` is inert because no web workspace is rendered. Effective Go, database, migration, SQLx, schema, frontend, application-contract, dev-app, custom repository, custom command-map, work, loop, or minimal-footprint authority is rejected when it would contradict the selected Rust-only shape.

The root/member Cargo manifests, root `clippy.toml`, seed source, member `AGENTS.md`, and scaffold README are one-time scaffold output and become project-owned immediately. `jig update` maintains the Jig harness but does not redefine that Rust project structure. The generated repository model has one neutral `workspace` component, and the root guidance documents workspace and crate ownership without application transport rules. Neither preset configures or recommends `scripts/jig dev`.

After init, run:

```sh
scripts/jig setup
scripts/jig check test
```

Setup creates `Cargo.lock`; commit it for either preset so locked checks and CI use the same dependency resolution.

Unreleased binaries render from checked-in embedded project and scaffold snapshots when `--template` is omitted. Template maintainers must refresh both generated snapshot sources with `JIG_REFRESH_EMBEDDED_TEMPLATE_SNAPSHOT=1 cargo check -p jig-bootstrap` after changing either template tree; do not edit the generated snapshot copies independently. Release builds package those snapshots, and acceptance tests compare their raw files and rendered Rust-only output with live template rendering.

When Git has an explicit `GIT_TEMPLATE_DIR` or configured `init.templateDir`, init mirrors that template into private staging before invoking Git. Only identity-stable regular files and real directories are accepted; symlinks, special files, linked-worktree markers, and object-store redirections are rejected before Git can follow or mutate them.

For local git template checkouts, `jig init` / `jig adopt` use a committed source:

- `--template-mode committed`: explicitly use the clean local `HEAD`
- omit `--template-mode`: use the same committed local-template behavior

## Required Keys

- `repo_name`: display name used in generated docs. During adoption, repo names inferred from Git remotes preserve dots such as `my.app`, while directory-name fallbacks keep the existing dash-sanitized form.
- `default_branch`: branch name used for base-ref comparisons
- `ci_github_runner`: `runs-on` value for GitHub Actions jobs. PostgreSQL browser
  E2E and Go PostgreSQL integration are the exceptions: their generated jobs use
  `ubuntu-latest` because service containers and the Docker daemon require Linux.
  Other generated jobs retain this configured runner and select Bash explicitly
  for repository-owned `run` steps.
- `work.gates` (contracts through v8): gate declarations that are still parsed and validated but no longer evaluated as completion policy; on legacy contract v2–v5 repositories they define the default check profile, and adoption uses them for its gate preview. See [`work` Shape](#work-shape)
- `agent_tooling`: agent-client tooling expected for this repository, including Jig Codex skills
- `template_source_url`: optional canonical template source URL for portable recopy/update
- `sqlx_enabled`: whether to generate SQLx and migration-specific contract pieces
- `rust_crate_roots`: repository-relative directories whose direct child directories are considered crates, including in contract-v6 component repositories

When `sqlx_enabled` is `true`, these additional keys are required:

- `rust_migration_dir`: SQL migration directory
- `rust_migration_layout`: closed migration representation. Use `flat_migrations` for ordinary timestamped SQLx migration files or `versioned_artifacts` for complete versioned schema trees. Older configs that omit the key default to `flat_migrations`.
- `rust_sqlx_metadata_dir`: committed SQLx metadata directory

For `flat_migrations`, SQLx checks validate numeric migration versions before
running the configured command. The migration-immutability policy check also
reports these conflicts, including newly added and uncommitted files. Prefixes
are parsed as SQLx `i64` versions, so `1_first.sql` and `01_second.sql` conflict.
One `.up.sql` and one `.down.sql` may share a version; duplicate forward or
rollback files and simple/reversible collisions fail with every conflicting path.

Validation reads only direct files in the canonical `migration_dir` (with the
legacy `rust_migration_dir` fallback). It does not combine child directories or
independent database migration sources. `versioned_artifacts` and a canonical
Goose-owned migration directory retain their existing policies. Repositories
with additional SQLx sources should validate each source in their project-owned
check command; Jig currently declares one repository-wide migration directory.

The migration-immutability check compares `migration_dir` with the requested
base and reports every existing file that was changed, deleted, renamed, or
changed type, in any layout. Markdown files there (`*.md`, such as an
`AGENTS.md` guide or a README) document the migrations: SQLx loads only `.sql`
files and Goose only `.sql` and `.go` files, so the check ignores changes to
them. A migration symlink can still load a Markdown file, so when either
compared revision has a symlink inside `migration_dir`, Markdown files there are
checked like migrations. Renaming a migration to Markdown is always reported.

For contracts through version 5, `backend_language = "go"` with `go_database = "postgres"` requires `migration_dir`, and Go backend identity cannot be combined with `sqlx_enabled = true`. Contract 6 does not persist that singular backend identity: components carry composable adapters, so one authored repository may contain Go and Rust/SQLx components. Recopy derives its compatibility-only singular fields from the complete component model rather than letting stale legacy fields reject that valid mixed model. A complete authored model and its string-valued `[commands]` map remain authoritative when loaded through answers-file init or footprint-changing re-adoption. Generated models are recognized against their stored compatibility projection so a footprint change can add or retire generated capabilities, while a structurally customized or mixed-backend model is retained. Explicit answers files with a malformed command map fail closed; automatic re-adoption can still repair malformed generated configuration.

Generated Go repositories use the root `go.mod` as their Go toolchain authority. For contract-v6 repositories, doctor and managed Go CI start at each `go` component root and use the nearest ancestor `go.mod` within the repository, deduplicating components that share a module. Every existing component-root directory segment must be a real directory rather than a symlink, so module discovery cannot escape repository authority. Doctor reads each module's required `go` directive, honors a newer optional `toolchain` directive, and requires the active Go runtime to satisfy the highest discovered version. CI asks Jig for the selector through the same bounded parser before `setup-go`, while its cache watches root and nested module, workspace, and vendor authority. Jig does not generate a second checked-in `.go-version` authority.

## Optional Keys

- `backend_language`: legacy contract-v5 application backend identity; accepted values are `rust` and `go`. Contract-v6 renders omit it and derive capability from component adapters.
- `go_database`: legacy contract-v5 Go database identity. Contract-v6 renders use the composable `go-postgres` adapter instead.
- `migration_dir`: backend-neutral, repository-wide migration policy directory. It takes precedence over the legacy Rust-specific `rust_migration_dir`; generated Go/PostgreSQL repositories use `internal/database/migrations`. A contract-v6 repository that declares native migration authoring must have exactly one native `migration-add` action. Its owning component must carry exactly one format adapter: `sqlx` or `go-postgres`.
- `schema_dump_enabled`: when `true` and `sqlx_enabled` is also `true`, the template renders schema dump and schema freshness commands; when SQLx is disabled, this is rendered as `false`. New init/adopt answers reject explicitly setting this to `true` while SQLx is disabled; `jig update --recopy` normalizes legacy SQLx-disabled configs back to `false`.
- `schema_dump_command`: command behind `scripts/jig sqlx schema dump` when `sqlx_enabled` and `schema_dump_enabled` are both `true`
- `sqlx_check_command`: command behind `scripts/jig check sqlx` when `sqlx_enabled` is `true`
- `bootstrap_command`: implementation behind `scripts/jig bootstrap`; `scripts/jig setup` invokes it between an initial doctor pass and minimum agent/contract verification. The generated harness-only default runs `cargo fetch` only when a root `Cargo.toml` exists, otherwise exits 0 with a stdout note. Generated package `bootstrap` scripts call the same Jig command. Rust bootstrap fetches Cargo dependencies and installs frontend dependencies. Go bootstrap tidies modules, installs frontend dependencies, and prepares sqlc/API client code from local schemas. Neither generated bootstrap requires application database/provider credentials or initializes a database. Database initialization is explicit: run `bash scripts/setup-database.sh` (or the package `database:setup` script) after exporting a nonempty `DATABASE_URL` or configuring the backend `.env`. An empty or unrelated `.env` fails before starting the application. The script creates or reuses the database and applies SQLx or Goose migrations using the configured role's existing authority; it never creates roles or grants permissions. `test:postgres` independently proves migrations and generated queries against a disposable database. These commands and scripts are project-owned after init, so update/recopy preserve overrides; existing projects can move database initialization out of their authored bootstrap command explicitly. See [migrating existing database bootstrap commands](developer-ux.md#migrating-existing-database-bootstrap-commands) for the upgrade steps. If a root `Cargo.toml` exists, Cargo errors are surfaced instead of skipped.
- `dev_command`: legacy project-owned dev command preserved only for older renders; `scripts/jig dev` uses `[dev]` and `[[dev.apps]]`
- `rust_fmt_check_command`: implementation behind `scripts/jig check fmt`; the generated default exits 0 with a stdout note when no root `Cargo.toml` exists, and otherwise surfaces Cargo errors
- `rust_clippy_command`: implementation behind `scripts/jig check clippy`; the generated default exits 0 with a stdout note when no root `Cargo.toml` exists, and otherwise surfaces Cargo errors
- `rust_test_command`: implementation behind `scripts/jig check test`; the generated default exits 0 with a stdout note when no root `Cargo.toml` exists, and otherwise surfaces Cargo errors
- `rust_test_locked_command`: implementation behind `scripts/jig check test-locked`; the generated default exits 0 with a stdout note when no root `Cargo.toml` exists, and otherwise surfaces Cargo errors
- `[commands].go_fmt_check_command`, `go_lint_command`, `go_test_command`, and `go_test_locked_command`: generated Go implementations behind `check fmt`, `lint`, `test`, and `test-locked`
- `[commands].sqlc_check_command`: PostgreSQL Go implementation behind `scripts/jig check sqlc`
- `web_package_manager`: currently `bun`
- `frontend_apps`: list of app definitions. A frontend app may use `dir = "."` when the app lives at the repository root.
- `dev`: Jig-native local development proxy settings and app definitions
- `execution`: supervision limits for long-running configured commands and workers
- `[work.tracker]` (contracts through v8): optional task-snapshot declaration that
  Jig no longer reads. It accepts only `kind = "beads"`, requires a portable canonical
  ULID `workspace_id`, fixes the store at the repository-root `.beads/`, and defaults
  `export` to `"manual"`.

The generated no-root-`Cargo.toml` Cargo defaults exit 0 and print a stable stdout prefix. The removed `work check` summary rendered that prefix as an intentional harness skip; no current command gives it special treatment.

Configured command values are committed repo configuration and run through non-login `bash -c` from the repo root with the user's normal process environment, except that Jig withholds the reserved vault passphrase variables (see [Vault Runtime](#vault-runtime)). They run in supervised process trees, use `[execution].command_timeout_seconds` (default 1,800; valid range 1–86,400), and retain at most `[execution].command_output_limit_bytes` from each stdout/stderr stream (default 67,108,864; valid range 1–1,073,741,824). Exceeding the capture limit terminates and reaps the process tree as an explicit failure; it is never reported as partial success, and the output captured before termination is still reported for diagnosis, as the `output_tail` of a run's target result. Internal Git and GitHub protocol commands keep a separate fixed 4 MiB bound. Codex workers, such as PR-repair workers, use a separately bounded last-message file as their authoritative result channel; their diagnostic transcripts may truncate at 4 MiB while the worker's evidence reports that truncation. Human-mode CLI progress is buffered within 64 KiB and delivered with a bounded best effort after supervision; JSON mode disables progress. Contracts 6 through 7 write configured commands under `[commands]` with component-scoped keys such as `api_test_command` and `web_test_command`; action runners refer to those keys, never to agent-supplied shell text. Treat changes to these values like changes to project-owned shell scripts. An action runner's optional `environment` map is the same checked-in execution authority: it intentionally inherits the caller environment and may override sensitive names such as `PATH`, loader controls, or Git variables, just as the reviewed shell command itself can. Jig-owned Bash probes are narrower: frontend dependency readiness and launcher-backed doctor proxy diagnostics remove inherited Bash startup files, directory lookup, shell-option/trace controls, and exported functions before execution so those controls cannot spoof or corrupt structured results. Ordinary configured checks and development commands retain the user's environment apart from those reserved vault passphrase variables. Jig-owned checks such as `scripts/jig check contract`, flat-layout `scripts/jig migration add NAME`, `scripts/jig check schema`, and the native `repo:file-budget` action run inside the binary; other repository-defined actions use their declared process runner even when their launcher selector also begins with `scripts/jig check`.

Full-harness templates seed `.jig/file-budget.toml` once and declare the language-neutral native `repo:file-budget` action. The repository-owned policy defines governed paths, exact physical-line and byte budgets, exclusions, and bounded expiring waivers; Jig supplies deterministic Git comparison, evaluation, findings, and evidence. Use `scripts/jig check repo:file-budget` for the authored action or `scripts/jig file-budget check|audit|explain|validate` for direct diagnostics. A repository may replace or remove the action, its `jig.file_budget` compatibility alias, or its verification-profile membership without changing the contract schema.

## Contract-v8 Repository Model

`[repository]` is the reviewed source of workspace identity. Its generated records are repeated as `components`, `actions`, `profiles`, and `default_check_profile` in `.agent/jig-contract.json`; runtime loading rejects a mismatch.

- `[[repository.components]]` declares `id`, a literal repository-relative `root` (`.` is allowed), optional description/tags/dependencies, affected propagation, adapter ids, guidance, and per-field provenance. A non-root component may not live under `.agent/`, whose harness and runtime contents are deliberately excluded from source identity. Component dependencies must be acyclic; action dependencies form a separate acyclic execution graph.
- `repository.tracker` (contract v9 or later) optionally declares `"beads"`: the root `.beads/` directory holds issue-tracker state that no check consumes, so it stays out of the source identity behind plan staleness and run input digests. It replaces `[work] receipt_metadata = ["beads"]`; see [Tracker state](public-contract.md#tracker-state).
- `repository.affected_ignore` is a reviewed list of repository-relative globs whose changes do not select executable targets during affected planning. Generated full repositories ignore `.env`, `.env.*`, their nested forms, named guidance files such as `README.md` and `AGENTS.md`, `docs/**`, license files, and `.github/**`; remove or narrow those defaults when a check consumes one of those paths. Patterns may never match `.jig.toml` or `scripts/jig`, and an explicit action input always takes precedence over an ignore. Every remaining unignored, unclaimed path continues to fail closed: generated defaults deliberately do not ignore arbitrary Markdown fixtures, `.gitignore`, `Makefile`, or `justfile`, because those files can change program inputs, source discovery, or invoked commands. The ordinary source fingerprint remains conservative and still records observed ignored dotenv paths for plan identity and run input digests, so a dotenv edit changes those digests even when it does not widen a Git-affected plan. Jig prunes a wholly ignored directory instead of searching generated dependency and build trees; unignore the containing path when it holds an intentional dotenv input.
- `[[repository.actions]]` declares a structured `{ component, action }` target, intent, effects, runner, repository-relative forward-slash input globs, target dependencies, optional `timeout_seconds`, result parser, compatibility aliases, and provenance. Action timeouts use the same valid 1–86,400 second range as `[execution].command_timeout_seconds`; omission inherits that repository default, while an action value is the more-specific override. Overrides are accepted for supervised command runners and the cooperatively supervised native schema runner. Other bounded in-process native operations reject an override because Jig cannot safely preempt them midway through a mutation; they check the deadline before entry, and a returned completion is authoritative because effects may already be durable. Inputs may intentionally name paths outside the component root to declare repository-global inputs, but may not be anchored under the unobserved `.agent/` tree. Affected selection unions action inputs at component scope: a matching path retains every selected candidate target on that component rather than pruning sibling actions independently.
- `[[repository.profiles]]` declares a stable id and exact structured targets. `repository.default_check_profile` selects the profile used by bare `jig check`.

Contract v8 actions choose one of three runner kinds. `argv` starts `program`
directly and passes each `args` entry as one operating-system argument. A string
entry is literal; `{ argument = "message" }` binds that whole position to a
named string declared by the action. An omitted optional value omits its
position; an explicitly empty value passes an empty argument. Values are never
split, expanded, or parsed again. Executable text without an interpreter header
fails with an execution-format error instead of falling back to a shell. The
program, working directory and environment
are checked-in literals and cannot contain argument references.

```toml
[repository.actions.runner]
kind = "argv"
program = "scripts/example-check"
args = ["--message", { argument = "message" }, "literal * $HOME"]
```

`kind = "shell"` explicitly selects compatible non-login `bash -c` execution
and references a key in `[commands]` with `command = "example_command"`.
Shell runners accept no generic argument declarations or interpolation. Existing
migration aliases retain their separate `NAME` environment compatibility contract.
Both process runners support the same optional `working_directory` and
`environment` fields and use Jig's existing effect approvals, repository leases,
timeouts, cancellation, output bounds and result parsing. Native operations keep
`kind = "native"`.

V8 introduces argument declarations and explicit process runners together. It
rejects the implicit `command` runner. Versions 6–7 retain their original command
behavior, and v7 native file budgets remain supported. Older runtimes reject v8
manifests before execution. Rendering v8 upgrades legacy command runners to
explicit shell and preserves
already-authored argv and shell choices on recopy.

Contract v8 and later actions may declare up to 32 named string arguments. Argument names
use `[a-z][a-z0-9_-]*` and at most 64 bytes. Each declaration requires
`type = "string"` and `max_bytes` in 1–4096; `required` and `allow_empty` default to
false. Bounds count UTF-8 bytes. No defaults, secret types, JSON values, variadics,
or shell interpolation are supported. For example, within a `[[repository.actions]]`
entry:

```toml
[repository.actions.arguments.message]
type = "string"
required = true
max_bytes = 256

[repository.actions.arguments.note]
type = "string"
allow_empty = true
max_bytes = 1024
```

The resolved manifest carries the same `arguments` map on the action. Inspect a
target with `jig info target api:generate` to see its declarations. Bind values
with `jig run api:generate --arg api:generate:message=example --explain`. Strings retain their exact bytes. V8 native
migration authoring requires exactly `name = { type = "string", required = true,
allow_empty = false, max_bytes = 200 }`; other current native operations accept no
general arguments. Declaration-bearing sources require contract v8 or later; v6/v7 retain their legacy native migration-name validation without a
declared byte limit. Command-backed `jig migration add NAME` aliases retain their
existing `NAME` environment interface across update and recopy, independently of
generic argument declarations.

Managed language test workflows resolve compatibility aliases such as `jig.fmt_check`, `jig.lint`, `jig.clippy`, and `jig.test_locked` while rendering, then invoke the resolved canonical `component:action` targets. Recopy retains a language workflow for an authored contract-v6 model only when each required alias resolves exactly once to a read-only check on a component owned by the expected adapter, including a valid read-only dependency closure; an adapter alone does not imply those scaffold conventions. Repository-policy jobs that use native adapter policy remain independently composable.

`result_parser = "json_lines"` is a closed machine-output protocol, not a mixed log parser. Every nonblank stdout line must be one strict `Finding` JSON object containing only the documented fields; banner text, progress output, malformed JSON, and unknown fields fail the target even when the process exits zero. Human-readable logs belong on stderr. Parsed `error` findings also fail an exit-zero target, while `notice` and `warning` findings remain successful diagnostics. Use the default `exit_code` parser when stdout is ordinary tool output.

Contract-v6 roots and input patterns are validated while the repository catalog
loads. `scripts/jig check --affected BASE` resolves the selected/default profile
or explicit target candidates, filters them with the Git changes from `BASE`,
and then adds action dependencies. Direct input and configured component
propagation reasons appear in `--explain` and JSON output. A change to the
checked-in `.jig.toml` source selects every candidate because it can change any
target definition. Ignored `.env` and `.env.*` files beneath directories that
are not themselves ignored are execution inputs in the source fingerprint but
have no committed baseline, so their presence is
tracked separately from Git changes during affected planning. Presence alone is
considered only for actions that explicitly declare the dotenv path as an
input; it never becomes an unclaimed change or component-root fallback, so a
stable local dotenv cannot widen every affected run. Explicit inputs take
precedence over `affected_ignore` policy. The generated `.agent/jig-contract.json` is bound separately
through the canonical configuration digest; all `.agent/` harness and runtime
metadata is excluded from affected-path selection. If no declared input or eligible
component root claims a changed path, Jig fails closed by retaining every
candidate with an `unclaimed_input` reason; a comparison with no relevant
changes may still produce a valid empty plan. Paths matching reviewed
`repository.affected_ignore` patterns are removed before component-root ownership resolution, but never when an explicit action input matches the path;
the generated documentation defaults therefore do not expand an otherwise
source-scoped plan. Plans retain at most 100 reasons
per target and expose the complete reason count and digest when that preview is
truncated. Repository
planning and execution require a Git worktree:
the immutable plan identity, affected-path selection, and run input digests all
derive from Git state rather than a best-effort filesystem snapshot.

## File-Budget Policy And Diagnostics

Contract-v7 repositories can declare a read-only native action whose runner is
`{ kind = "native", operation = "jig.file_budget" }`. Its canonical policy is
the authored UTF-8 TOML file `.jig/file-budget.toml`. The action should declare
`inputs = ["**"]`: contract v7 applies that repository-wide pattern to the
file-budget target itself, including hidden source paths, without selecting
unrelated sibling actions. Repositories may replace or remove the authored
action; the direct diagnostic family remains available independently.

Policy version 1 is strict and accepts only `version`, `rules`, `exclusions`,
and `waivers`. A compact example is:

```toml
version = 1

[[rules]]
id = "application-source"
category = "source"
include = ["**/*.rs", "**/*.ts", "**/*.tsx"]
exclude = ["src/fixtures/**"]
notice_lines = 400
warn_lines = 500
max_lines = 800
max_bytes = 262144

[[exclusions]]
pattern = "clients/generated/**"
kind = "generated"
reason = "Regenerated from checked-in API authority"

[[waivers]]
id = "legacy-parser-split"
rule = "application-source"
path = "src/legacy/parser.rs"
ceiling_lines = 940
reason = "Parser extraction is tracked separately"
expires = 2026-11-30
```

Each current path must match at most one effective rule; rule order never
chooses a winner. Rules require at least one include and at least one line or
byte maximum. Optional notice and warning thresholds must be ordered below the
corresponding maximum. Top-level exclusion kinds are `generated`, `vendored`,
or `policy`; rule-local exclusions only remove that rule's match. Patterns are
repository-relative forward-slash globs and cannot escape the repository or
target `.git`, `.agent/**`, the policy file, or contract authority. The entire
`.agent/**` tree is outside the version-1 candidate universe.

A waiver names one exact path and rule, has at least one finite line or byte
ceiling, gives a reason, and expires after the named UTC calendar date. Jig
observes every waiver target independently of the changed-file set, so an
unrelated change cannot hide a missing, unsupported, or newly unmatched target.
Active waivers remain visible in findings and run evidence. Removing a
historical waiver does not grandfather its remaining debt.

Measurement is byte-oriented and streaming. An empty file has zero lines; each
LF terminates one physical line; a non-empty final segment without LF adds one.
CRLF therefore counts as one line. Bytes are exact selected-view content bytes.
UTF-8 validity, NUL bytes, comments, and blank lines do not change counting.
Matched symlinks, gitlinks, special files, changed-during-read files, incomplete
Git scope, and exhausted resource ceilings block rather than pass.

Use the built-in leaf diagnostics without creating a run or receipt:

- `scripts/jig file-budget check`
- `scripts/jig file-budget audit [--strict] [--tracked-only]`
- `scripts/jig file-budget explain PATH`
- `scripts/jig file-budget validate [--staged]`

`check` and `explain` accept zero or one of `--base REF`, `--exact-tree OID
--provenance explicit|push_before`, `--staged`, or `--strict-inventory`, plus
hard-capped `--max-candidates` and `--max-total-bytes` diagnostic overrides.
With history, zero selectors use the configured default-branch merge base; an
unborn repository uses its hash-format-correct empty tree. Audit inventories
tracked and nonignored untracked regular files unless `--tracked-only` is set,
and is informational unless `--strict` is set. `--json` emits
`jig.file_budget/report-v1`. Direct exits are 0 for pass/informational audit, 1
for policy violations, 2 for invalid invocation or policy, and 3 for blocked,
cancelled, or timed-out authority.

CI should invoke the authored action and pass comparison authority explicitly,
for example `scripts/jig check repo:file-budget \
--comparison-exact-tree "$BEFORE" --comparison-provenance push_before`. Jig
does not inspect provider environment variables.
An all-zero push-before identity resolves to the correct empty tree. A missing
nonzero identity gets one 60-second, depth-one exact-object fetch from `origin`
without updating refs, tags, or `FETCH_HEAD`, then blocks unless the checked-in
native configuration explicitly selected authenticated strict-inventory
fallback. Pull-request callers can use `--base REF` merge-base authority. The
same tagged comparison object is recorded in run plans.

Generated frontend commands use `scripts/check-webapps.sh check-one` so `web:test` validates only the `web` component while preserving dependency setup and coverage enforcement. Generated frontend components do not depend on the backend component: their checks read their own inputs, including `openapi/**` and the generated API clients, so a backend-only change cannot change their results. A frontend whose package scripts compile or run backend code must declare those files as inputs, or declare the dependency with `depends_on` provenance `declared`. Fresh Rust/React and Go/React scaffolds also declare a repository-wide contract-drift target, and a Rust/React scaffold with an admin frontend a public-boundary target that guards its admin API (a Rust repository keeps a saved one, since the admin API can outlive its admin app, and one that its owner removes stays removed on update and re-adoption), because the same transaction creates their `scripts/contracts.mjs` implementation. The drift target regenerates the API clients from the committed OpenAPI documents and compares them, while a backend `openapi` target proves that the committed documents match the backend. It runs only the scaffold's committed-document tests, uncached because Go ignores files outside the module when it replays a cached pass, and fails unless each of them passed, so a customized general test command or a renamed document test cannot skip them; it reads the backend test inputs and `openapi/**`. The generated Rust and Go workflows run every read-only `openapi` target of a component in their language, whatever adoption or the owner named that component. Adoption generates this target, like the other backend targets, only for a backend at the repository root. A Go backend's target builds the module outside any `go.work` workspace, as releases do, and changes no lockfile or checksum file, so `go.mod` and `go.sum` must resolve every dependency; a backend that needs workspace modules sets `api_openapi_command`, which updates keep, as they keep the other backend commands. A repository upgraded from an earlier version keeps a drift target that also reads the backend sources, manifests, and lockfiles, because its own `scripts/contracts.mjs` still exports the documents from the backend; the drift target's generated description records which kind of script it runs. Such a repository gains the document target only when its owner asks, with `jig update --add-openapi-check`, since the target runs the scaffold's document tests by name and those belong to the application, which may have renamed, moved, or disabled them; the target then runs `api_openapi_command` if the owner set one. Until then its drift target keeps the description that earlier generators wrote, and each update notes how to add the target. A document target that its owner removes stays removed on update and re-adoption. Removing the document target from a current model leaves the drift target reading only the contract surface, without backend-to-document freshness. Adoption of an existing frontend does not infer those scaffold-specific targets merely from app presence; an existing authored v6 repository model remains authoritative on recopy. A declared contract target fails immediately when its runner file is missing instead of producing empty success evidence. Aggregate `jig.typescript_*` tools remain compatibility actions and are not members of the default profile.

Contracts that declare `"kind": "native"` tools require a runtime that supports the repository contract epoch. Use `scripts/jig`; it probes the repository, required tools, and requested build profile before selecting any development, cached, PATH, or newly installed binary.

`jig adopt --json` includes a `detection_report` object that records inferred values before rendering. It contains `summary`, `scope`, `repo_name`, `default_branch`, `rust_crate_roots`, `sqlx_enabled`, `rust_migration_dir`, `rust_migration_dirs`, `rust_sqlx_metadata_dir`, `web_package_manager`, `frontend_apps`, `ci_github_runner`, `signals`, and `warnings`. Adopt previews by default with `render_mode = "preview"`; pass `--write` to apply the rendered managed files with `render_mode = "copy"`. Pass `--minimal` to render only `.jig.toml` and `.agent/` scaffolding (no scripts, workflows, or agent context files); the render stores `harness_footprint = "minimal"` and the JSON report includes `harness_footprint`. Minimal renders retain frontend and dev metadata but omit TypeScript commands, tools, gates, scripts, workflows, and package validation until a full re-adopt. Package-manager lockfiles are reported and applied only when the full frontend harness is enabled. Scan warnings include up to 19 concrete entries plus an omission notice when more were found. `rust_migration_dirs` is informational; only `rust_migration_dir` is applied. When SQLx is detected without migration or metadata directories, adopt warns and synthesizes the default `migrations` and `.sqlx` paths unless overridden. Adopt never picks between ambiguous migration directories or uses another tool's migrations, such as Goose; it reports the candidates and requires `--rust-migration-dir` instead.

Full-harness adoption also reports `adoption_profile.file_budget`. The bounded
preview classifies and measures candidate files using the existing authored
policy or the policy that would be seeded, and reports extensions, proposed
rules and exclusions, current debt, recognized legacy exception markers, and
any native resource-ceiling proposal. New or increased over-budget debt carrying
a legacy marker requires an explicit policy waiver. Drafts deliberately leave
`reason` and `expires` null and set `authorization = "human_required"`; preview
remains read-only, while `adopt --write` refuses all mutation until a human adds
the waiver to `.jig/file-budget.toml`.

Migration from the former generated Rust checker is deliberately two-update.
The first update seeds or preserves the authored policy, upgrades exact
generated action authority, records a bounded identity-only legacy asset record,
and retains the existing file. Commit that update. A later update evaluates
`repo:file-budget` itself, against the merge base with the default branch and
within a 10-minute deadline; no earlier check run is needed. It retires the
recognized file only when that evaluation passes with complete evidence, the
source and policy do not change while it runs, active waivers carry an expiry,
and the staged update keeps the generated action authority. An update that
itself changes native authority or evaluated source keeps the file; commit it
and update again. Just before deleting the file, the update evaluates again and
rolls back, keeping the file, unless the configuration and input digests, source
fingerprint, policy digest, and comparison still match. A failed or incomplete
evaluation keeps the file, and the update report names `scripts/jig check
repo:file-budget` to diagnose it. Unknown bytes, a non-executable
or non-regular file, and customized action authority are preserved rather than
deleted. Current templates and binaries contain no legacy checker source.

## Accepted Key Summary

**Upgrade from 0.3.0:** `[status]` and `[[status.providers]]` are unknown configuration. Remove those tables when upgrading. 0.3.0 still accepted them.

Jig rejects unknown `.jig.toml` keys so stale template answers fail early. The accepted top-level keys are `_src_path`, `_commit`, `_template_mode`, `_template_local_path`, `repo_name`, `default_branch`, `ci_github_runner`, `template_source_url`, `harness_footprint`, `backend_language`, `go_database`, `sqlx_enabled`, `rust_crate_roots`, `rust_migration_dir`, `migration_dir`, `rust_migration_layout`, `rust_sqlx_metadata_dir`, `schema_dump_enabled`, `schema_dump_command`, `schema_docs_dir`, `schema_check_command`, `sqlx_check_command`, `migration_add_command`, `application_contracts_enabled`, `bootstrap_command`, `contract_check_command`, `dev_command`, `rust_fmt_check_command`, `rust_clippy_command`, `rust_test_command`, `rust_test_locked_command`, `web_package_manager`, `frontend_apps`, `frontend_workspace_roots`, `repository`, `commands`, `vault`, `dev`, `work` (through contract v8), `loop`, `execution`, and `agent_tooling`. `jig_version` remains a legacy accepted input only so contract v2/v3 repositories can preserve their internal config/manifest consistency; v4 and later renders omit and ignore it. `backend_language`, `go_database`, and the language-shaped command fields remain accepted for v5 migration but are omitted from v6 renders. `schema_check_command`, `migration_add_command`, and `contract_check_command` are likewise legacy accepted keys for older rendered repos; new renders use native binary implementations.

Nested accepted keys are:

- `[commands]`: command names made from lowercase ASCII letters, numbers, and underscores; names must start with a letter and end in `_command`
- `[repository]`: `default_check_profile`, `affected_ignore`, `tracker` (contract v9 or later), `components`, `actions`, `profiles`
- `[[repository.components]]`: `id`, `root`, `description`, `tags`, `depends_on`, `propagate_affected_to_dependents`, `adapters`, `guidance`, `provenance`
- `[[repository.actions]]`: `target`, `description`, `intent`, `effects`, `runner`, `inputs`, `depends_on`, `timeout_seconds`, `result_parser`, `legacy_aliases`, `provenance`
- `[[repository.profiles]]`: `id`, `description`, `targets`, `provenance`
- `[[frontend_apps]]`: `name`, `dir`, `coverage_threshold`, `kind`, `role`
- `[vault]`: `scope`, `scope_id`, `allow_global`
- `[dev]`: `proxy_port`, `https_port`, `https`, `http2`, `lan`, `tld`, `workspace_discovery`, `apps`
- `[[dev.apps]]`: `name`, `dir`, `kind`, `command`, `argv`, `port`, `host`, `proxy`
- `[execution]`: `command_timeout_seconds`, `command_output_limit_bytes`
- `[work]` (contracts through v8; v9 rejects it): `receipt_metadata`, `tracker`, `checks`, `gates`, `iteration_profile`, `refinements`; `iteration_profile` and `refinements` are accepted with any value but ignored, and `jig update` drops them
- `[work.tracker]`: `kind`, `workspace_id`, `export`, `manual_export_guidance`; the
  current `beads` kind accepts only manual export and no configurable store root
- `[[work.gates]]`: `id`, `kind`, `tool`, `target`, `profile`, `conclusion`, `skill`, `fail_on`, `severity`, `scope`, `model`, `required`; check gates also accept `paths`, `paths_ignore`, and `reuse`
- `[[work.refinements]]`: retired; entries are accepted without validation and ignored
- `[loop]`: `lease_ttl_seconds`, `max_attempts`, `backoff_seconds`, `workflows`
- `[[loop.workflows]]`: `id`, `kind`, `enabled`, `lease_ttl_seconds`, `max_attempts`, `backoff_seconds`, `codex_home`, `schedule`, `timezone`, `prompt_file`, `model`, `sandbox`, `checkout`, `prepare_command`
- `[agent_tooling.codex]`: `marketplaces`
- `[[agent_tooling.codex.marketplaces]]`: `id`, `source`, `plugins`

## `loop` Shape

PR conflict validation uses independent baselines. `AUTO_MERGE` limits the ordinary conflict/whitespace check to worker-authored changes, while a separate comparison with the observed PR head disables whitespace rules and rejects conflict markers that the merge introduced but the worker left behind.

Git repositories keep the authoritative schedule ledger, initialization marker, and lock below the checkout's worktree-specific Git metadata directory. Codex `workspace-write` protects Git metadata. The protected ledger is the mutation commit point. Before creating protected authority, Jig durably refreshes the checkout-local recovery ledger and changes its initialization marker from public authority to a protected-cutover-pending state; it publishes the protected ledger and marker next, then finalizes the checkout witness before any protected mutation may run. A pending cutover resumes from that public recovery ledger only while Git authority is resolvable. Later reads interpret both pending and final witnesses independently of Git metadata and fail closed rather than promote the replica when protected authority is unavailable. After cutover, the checkout-local `.agent/runtime/loop/schedule.json` is only a compatibility and diagnostic replica: current runtimes ignore worker changes to it, retry its publication on later authoritative writes, and never let a ledger-replica publication failure discard or ambiguously fail an already committed protected transition.

PR-manager branch-lease loss is phase-sensitive but always fail-closed around a prepared checkout. Loss after a worker failure retains even an otherwise clean checkout; loss before worker start retains the checkout as `needs_attention` instead of racing a new lease owner by force-removing that shared path.

The default `noop-status` workflow is read-only and does not invoke Codex. Configured `github_pr_status` workflows inspect GitHub without Codex, while `pr_manager` workflows may run an unattended `codex exec` worker to repair an eligible pull request:

```toml
[loop]
lease_ttl_seconds = 900
max_attempts = 3
backoff_seconds = 300

[[loop.workflows]]
id = "pr-manager"
kind = "pr_manager"
codex_home = "work"
```

`codex_home` is optional and valid for `pr_manager` and `codex_task`. It accepts the same conventional home names and explicit path forms as `scripts/jig codex launch`: `work` resolves only as `~/.codex-work`, `codex` and `default` resolve only as `~/.codex`, and explicit relative paths such as `./.codex-automation` resolve from the repository root. Use an explicit path for a home outside those conventional locations. Configured bare names never fall back to ambient `CODEX_HOME`. A repository-relative home is repository-controlled and may load Codex configuration such as MCP servers and model providers from tracked content; use one only in a repository you trust. Jig validates and canonicalizes the configured directory once at the workflow boundary, then sets `CODEX_HOME` explicitly for each `codex exec` worker. A missing or invalid home fails the tick. When `codex_home` is omitted, the worker preserves existing behavior by inheriting ambient `CODEX_HOME`. PR-repair worktree names use a digest of the workflow ID rather than the ID as a path component, so otherwise-valid IDs containing path separators cannot redirect worktree creation outside `.agent/runtime/loop/worktrees/prs/`.

After remote-head and occurrence reservation preflight, PR-manager retries remove and recreate any authenticated existing repair worktree instead of reusing ignored or nested content. Branch-derived worktree components use a bounded readable prefix plus a digest of the complete branch name. Merge and repair commits receive the Jig author identity only for that Git command, so the repository's configured `user.name` and `user.email` are not changed. Conflict repairs use Git's `AUTO_MERGE` tree as their whitespace-validation baseline. Immediately before commit, Jig recollects the complete bounded review-thread snapshot and retains the completed local repair without pushing if the PR head, actionable trusted-thread membership, reviewer authorization, or any other witnessed mutation authority differs from the worker snapshot. Review replies as well as resolutions are skipped if a complete live thread witness differs from the same worker snapshot.

Use the compiled `codex_task` kind to run a durable prompt on a five-field cron schedule:

```toml
[[loop.workflows]]
id = "nightly-maintenance"
kind = "codex_task"
schedule = "0 2 * * *"
timezone = "Europe/Prague"
prompt_file = ".agent/tasks/nightly-maintenance.md"
codex_home = "work"
sandbox = "workspace-write"
checkout = "worktree"
prepare_command = ["./scripts/prepare-task.sh"]
```

`prepare_command` is optional and applies only to isolated `codex_task` worktrees. It is a non-empty argument array executed directly, without a shell, after Git creates the detached checkout and before the worker starts. The command runs from that checkout through `codex sandbox` with the task's `read-only` or `workspace-write` policy, including managed Codex restrictions, and inherits the selected `codex_home`. It uses the configured command timeout and bounded output capture. A missing sandbox capability or command, failed exit, timeout, or cancellation prevents worker launch and retains the worktree for inspection. Jig records the preparation status and bounded output in the task action and the occurrence's evidence. The repository command owns dependency freshness and cache location; the example script should install only what its lockfiles authorize and keep writable caches inside the checkout. Removing the option restores the previous behavior for future tasks. Earlier Jig runtimes reject the unknown option at configuration load, so deploy the supporting runtime before enabling it.

`worktree` is the safe default for inspection-only tasks, but Jig does not merge
changes from that detached checkout. A task that must update the selected
repository, such as recording Beads issues, needs `checkout = "repo"`; repo mode
requires a clean checkout at startup and a clean result, normally an explicitly
authorized commit. Repo-mode prompts must also avoid nested state-writing Jig
commands, such as contract-v6 checks that append run history, because they
leave the checkout dirty. See
[Scheduled Codex Tasks](codex-task-operations.md) for checkout guidance, prompt
rules, scheduler installation, validation, and recovery examples.

Workflow execution leases and attempt budgets remain worktree-specific. PR-manager branch leases are different: they live in `jig/loop/branch_leases.json` below the repository's common Git directory, so dispatchers in linked worktrees serialize mutation of the same remote branch; manual and scheduled PR-manager runs validate this authority before claiming an occurrence. Stop older dispatchers before adopting this authority cutover. PR head identity is normalized strictly from GitHub CLI's separate `headRepositoryOwner.login` and `headRepository.name` fields; the composite repository field is not treated as mutation authority. Review-reply reconciliation binds the trusted-feedback generation and repair commit, so retry wording cannot create a duplicate response to the same feedback; resolution rechecks the complete comment ID/update/body generation. Worktree authority and PR action evidence preserve non-UTF-8 Unix path bytes in a tagged ledger representation, while cleanup retains the native path rather than reconstructing filesystem authority from serialized evidence; Git metadata path pointers and command output remain byte-preserving until filesystem use. An unexecuted retry may remove only a repair worktree created by that retry; a pre-existing retained worktree remains attention evidence.

Protected lease and attempt replacements sync both the new file and its containing Git-metadata directory before publication returns.

The normalized GitHub observation has its own 16 MiB serialized-evidence limit and does not retain duplicate raw payloads. Each tick records its detailed evidence once, in its occurrence's evidence document; dispatch output expands the nested tick and records nothing further. An evidence document above 4 MiB replaces the observed snapshot with an omission summary.

For a manual tick that does not need attention, the durable occurrence remains live until the tick's evidence is recorded and stages available worker evidence before that write. Jig then records the occurrence's terminal state in loop history. A failed evidence write instead terminalizes the same occurrence as `needs_attention`, so another manual or scheduled run cannot repeat side effects across an evidence gap. If the staged record expires before finalization, stale reconciliation preserves its diagnostic while adding expiry context.

Loop execution fails closed at its mutable boundaries. Every Git-backed entrypoint that can publish schedule state verifies that `.agent/runtime/loop` is ignored before mutation, independent of workflow kind. Schedule storage plus retained task and PR worktrees reject symlinks in every managed path component, not only at the final directory. In Git repositories, lease ownership and retry-attempt budgets use the same worktree-specific protected Git-metadata directory as schedule authority, outside a repo-mode workspace-write worker's writable surface. The first mutation migrates any legacy `.agent/.cache/loop` record under both locks and replaces it with an older-runtime rejection marker; non-Git fixtures keep using the checkout cache through no-follow directory capabilities. A manual tick blocked by an occurrence requiring acknowledgement or by a retained worktree returns a structured `needs_attention` result without starting the worker or recording evidence; overlap with a live occurrence similarly returns structured `waiting` evidence. Repo-mode Codex tasks require the shared checkout to be clean before worker launch, so existing user work is never adopted as task output. Because that writable root contains every managed task and PR worktree, a shared-root occurrence is mutually exclusive with all live or unacknowledged workflow occurrences and with every retained worktree, including acknowledged evidence; isolated workflows resume only after the shared occurrence finishes, while a repo-mode workflow resumes only after retained paths are removed. PR-manager repair checkouts detach at the immutable head object observed in the GitHub snapshot. A PR head is writable only when GitHub explicitly reports `isCrossRepository = false` and the observed head repository's full owner/name identity equals the repository snapshot; missing, malformed, or mismatched metadata is skipped before branch lease acquisition. Preparation requires the remote ref to still equal that observed object, and publication requires both a descendant repair commit and an exact expected-head lease, so any concurrent branch advance, rewind, or deletion fails instead of redirecting or resurrecting history. Before committing, Jig requires Git's index to contain no unresolved merge entries, checks Git-defined whitespace errors only in worker-authored changes, and rejects conflict-marker diagnostics shared by both merge-parent comparisons. Marker examples inherited from either parent therefore remain valid while Git-introduced merge markers remain blocked. Review-thread comments are paged backward to a bounded safety limit so older trusted feedback remains visible. A truncated open-PR list invalidates the repository-wide candidate set, so `pr_manager` reports a failed action and performs no attempt cleanup or branch mutation until a complete list is available. A truncated review-thread connection or nested comment history instead makes only that PR ineligible and produces a retryable `waiting` action; other completely observed PRs remain eligible in the same tick. The complete observation shares one 256-request, 16-MiB-response, 10,000-review-item, ten-minute budget across repository metadata, PRs, checks, GraphQL pages, and collaborator permissions. Review-thread prechecks, mutations, and reconciliation separately share an aggregate deadline scaled by unique actionable worker intents up to ten minutes, plus per-intent command deadlines and request slices that prevent one thread from starving later intents. Known viewer capability denials are reported as skipped without issuing their impossible mutation. Budget exhaustion fails closed, and an already-incomplete comment history triggers no permission lookups.

Review text is an instruction boundary for the unattended PR-manager worker. Jig resolves each review-comment author's effective repository permission through GitHub's collaborator-permission API and treats only effective `admin` or `write` permission as trusted. Permission lookup failures fail closed. Untrusted unresolved threads remain observable in the GitHub status snapshot but do not make a PR repairable. The worker prompt receives an explicit projection that omits raw GitHub payloads, PR titles, and all untrusted comment bodies; only trusted unresolved comments can be replied to or resolved. Immediately before replying or resolving, Jig rechecks both the complete comment witness and the PR head returned with that thread; a head other than the pushed repair version skips the mutation as stale. The Codex sandbox remains an enforcement boundary, not a substitute for trusted prompt sources.

`schedule` uses minute, hour, day-of-month, month, and day-of-week fields; seconds, years, and expressions with no possible calendar occurrence are rejected. `timezone` is an IANA name and defaults to `UTC`. A nonexistent spring-forward wall time is skipped, while a repeated fall-back wall time runs once. A `codex_task` requires both `schedule` and a repository-relative `prompt_file`. Repository-relative prompt symlinks are supported only while their full resolution remains inside the repository; absolute symlink targets and escapes are rejected. Prompt files are limited to 1 MiB of UTF-8 text. `sandbox` defaults to `read-only` and permits only `read-only` or `workspace-write`; `checkout` defaults to an isolated detached `worktree` and may be explicitly set to `repo`. The generic loop mutation preflight verifies that `.agent/runtime/loop` is ignored by Git; isolated Codex mode additionally verifies its task-worktree root. Repositories adopted before those rules were managed must run `scripts/jig update --recopy`; Jig fails before publishing loop state or task output when the ignore rule is absent. `model` is optional. A scheduled task runs unattended and auto-approved, so treat its loop configuration and prompt file as trusted repository executable input; the configured sandbox limits the worker but does not make unreviewed repository instructions safe to execute.

Manually validate a configured task with `scripts/jig loop tick --workflow nightly-maintenance`. A manual tick publishes a durable occurrence after it acquires the workflow execution lease and keeps it in loop history after the tick finishes; `scripts/jig loop show <occurrence>` reports what it did. A retained checkout remains visible to `loop status` and `jig ui` and blocks another manual or scheduled run for that workflow until cleanup; an ambiguous result requires inspection and the same acknowledgement as scheduled attention. Scheduled `codex_task` workflows deliberately do not support `loop run`, because repeated reconcile ticks would execute the same task more than once; use `loop tick` for one manual execution or `loop dispatch` for its durable schedule. Run `scripts/jig loop dispatch` every minute from cron, systemd, launchd, or CI to execute due occurrences. On the first dispatch, the most recent scheduled instant is due; after that, missed intervals coalesce to the most recent unclaimed occurrence. Before publishing a durable occurrence claim, dispatch validates lease and attempt coordination state. Malformed attempt JSON is reset to empty and reported as `attempts_reset` state evidence; malformed lease JSON fails closed because an unreadable file may still represent a live mutual-exclusion claim. In a Git checkout, the authoritative files are `jig/loop/leases.json` and `jig/loop/attempts.json` below that worktree's resolved Git metadata directory; non-Git fixtures use `.agent/.cache/loop/`. To recover malformed lease authority, first stop every Jig dispatcher and loop worker using that checkout and confirm none remains; only then remove the authoritative lease file and restart dispatch. Never reset it while a worker may still be live. Other coordination-state I/O failures also fail before the claim, and loop-state lock acquisition times out after 30 seconds instead of blocking a scheduler indefinitely. A setup failure or cancellation after claiming but before the worker starts abandons the claim and reports a typed retryable pre-execution action, so a later dispatch can retry the same scheduled instant. If checkout cleanup leaves a worktree behind, Jig instead records the unexecuted occurrence as `needs_attention` with that path so evidence remains discoverable. In Git repositories, successfully published claims are synced to the authoritative worktree-specific Git metadata ledger before worker side effects begin and mirrored under ignored `.agent/runtime/loop/` for compatibility and inspection. The checkout initialization marker records that protected authority owns the replica, so a surviving stale replica cannot replace both lost protected files. Preserve the repository's Git metadata and `.agent/runtime/loop/` retained worktrees when an external scheduler recreates or deploys the checkout. Non-Git fixtures use the checkout-local ledger as their authority. Corruption observed after workflow work begins remains an explicit state error rather than being silently reset. A retained worktree remains linked to the original Git checkout; copying or moving a checkout does not make those links portable by itself. When the main checkout and linked worktrees move together, run `git worktree repair` in the new location before relying on retained-worktree paths. Current Jig migrates legacy schema-1 and prior durable schema-2 or schema-3 ledgers to schema 4 before dispatch, leaves a schema-4 downgrade marker in the former cache location, and publishes `schedule.initialized` beside each durable ledger. On their first Git-backed lock-taking access, current lease and attempt stores likewise migrate their checkout-cache values into protected authority. Their marker carries a recovery snapshot only until protected publication succeeds, then becomes a state-free downgrade barrier; if protected coordination authority later disappears, current runtimes fail closed instead of re-adopting that stale cutover snapshot. New schema-4 claims always record whether they use the shared checkout. Markerless `running` or `needs_attention` records from earlier schemas conservatively block shared-checkout admission until finalization or acknowledgement, while known isolated records remain workflow-local. The protected initialization marker remains authoritative after cache or replica cleanup; it makes a missing protected schedule ledger fail closed rather than defaulting to empty state. Earlier runtimes reject the resulting schedule and coordination markers. Stop older Jig dispatchers during either writer cutover and do not downgrade after protected state is published. If protected schedule or coordination authority is lost after initialization, dispatch and status reads fail closed; restore the worktree-specific Git metadata state from recovery storage before dispatching again.

Losing a workflow or occurrence lease terminates its worker, and finalization verifies that the workflow lease is still owned and unexpired. A lost workflow lease after execution begins makes the occurrence `needs_attention`; an expired running claim does the same rather than being retried automatically because its side effects may be ambiguous. Transient workflow-lease and occurrence-claim renewal errors are retried on a shorter bounded interval while at least one normal renewal interval remains for cancellation and terminal recording; every renewal lock attempt is capped by that remaining interval, and the schedule ledger's ordered legacy and authority locks share one deadline. Definite ownership loss remains immediately terminal. A stale reconciler may record the generic attention transition before the original worker finishes; while that exact record remains unacknowledged and contains no worker evidence, only its original owner may enrich it with its late worker-invocation flag, retained worktree, and ambiguity diagnostic, without changing the reconciliation timestamp. A live durable occurrence retains admission authority after its workflow lease is released and until terminal finalization, so overlapping manual or scheduled work is deferred rather than entering that gap. Outstanding `needs_attention` occurrences are never history-pruned and keep later dispatch results unsuccessful. The claim transaction blocks overlapping workflow or shared-repository scope while an occurrence is live or requires acknowledgement, which bounds ambiguous-history growth and prevents overlapping dispatchers from executing stale work after a newer occurrence is recorded. After inspecting its evidence with `scripts/jig loop show <reported-id>` and any retained worktree, run `scripts/jig loop acknowledge-occurrence --occurrence <reported-id>`. Status and acknowledgement use the same expiry rule: an expired record still stored as `running` can be acknowledged directly, and the acknowledgement reconciles it atomically. Acknowledgement is an explicit terminal transition: it clears the alert but keeps the schedule instant recorded, so the task cannot rerun; if a newer instant became due while attention was unresolved, the next dispatch may then run that coalesced occurrence. One workflow's schedule-evaluation failure is attached to its workflow as `schedule_state_error` and to the top-level `state_errors`, leaving other workflow, lease, attempt, and occurrence status visible. Post-work aggregation failures are reported in the dispatch output as `state_errors` instead of discarding evidence for already completed work. `loop run` continues after workflow-reported failed actions and preserves an unsuccessful aggregate result; configuration, persistence, evidence, and other engine-level errors abort the command. A PR-manager worker cancelled after process start is recorded as `needs_attention` with its worker evidence and retained worktree; malformed worker output or a later failed Git step also retains a dirty checkout or local commit, while a clean unchanged checkout is removed as an ordinary failed attempt. A push that started but cannot be reconciled with the remote additionally preserves its candidate commit. Losing the PR branch lease after a worker or remote mutation starts is also `needs_attention`; the completed action, worker evidence, worktree, and pushed head remain available for reconciliation instead of being flattened into an ordinary retry. Scheduled execution stops at either ambiguous occurrence until acknowledgement instead of treating it as an ordinary retryable failure. Because every `checkout = "repo"` task mutates the same repository root, repo-mode tasks share one repository-local execution lease even when their workflow IDs differ; isolated worktree tasks retain per-workflow leases. A repo-mode task that leaves the shared checkout dirty, whose final checkout state cannot be verified, or whose worker ends ambiguously after starting becomes `needs_attention` and blocks another scheduled occurrence until acknowledgement. If a successful repo-mode task creates a clean commit, the current dispatch stops after that task; the next dispatch reloads workflow settings and prompts from the new repository revision instead of combining old settings with new files. Jig records loop evidence under Git metadata rather than in the checkout, so a worker must leave the shared checkout itself clean. Uncommitted changes to a legacy `.agent/state/receipts.jsonl` count as dirty like any other path. A clean successful worktree is removed, while a worktree with uncommitted changes, new commits, or a failed worker is retained and reported by `loop status` and `jig ui`. Retained-worktree occurrence records are excluded from bounded history pruning while their paths exist; inspection errors fail closed as retained. Acknowledging an ambiguous occurrence clears its alert but does not discard a retained worktree; the same claim transaction continues reporting a retryable hard failure until that path is removed. This prevents a scheduled isolated task from claiming another occurrence while any retained worktree for that workflow still exists, bounding retained checkout growth without deleting diagnostic work. After preserving or discarding the result, remove a clean retained checkout with `git worktree remove <reported-path>`; Git refuses a dirty checkout unless you deliberately add `--force`. Once the path is gone, a later dispatch can run the still-due occurrence and a loop state update can prune old history normally. The external scheduler and machine must be running for local execution; Jig does not install or run a resident scheduler.

Bounded terminal history is ordered by actual completion/start recency, with the occurrence ID as a deterministic tie-breaker; manual occurrences whose `scheduled_at` is zero therefore retain the newest records rather than the oldest. Manual identities use the store-owned `workflow@manual:<item>` namespace, which cannot collide with numeric `workflow@<scheduled-at-ms>` identities even if a future caller supplies a numeric item key. Pruning reserves the workflow's latest scheduled occurrence inside that bound because it is also the dispatch watermark that prevents the same cron instant from running again. The UI labels manual records as manual and displays their start time rather than formatting the zero scheduling sentinel as the Unix epoch. Successful unexecuted abandonment suppresses only the expected typed ownership-loss diagnostic from stopping a claim that was deliberately removed. Any other renewal shutdown error remains visible as state evidence.

PR-manager worktrees live below `.agent/runtime/loop/worktrees/prs/`, alongside other durable retained evidence. The active occurrence owner reserves the deterministic path before Git creates or reuses it, closing the crash window between checkout creation and terminal occurrence evidence. Worktree preparation reports any partial or registered checkout as a cleanup candidate but never removes it directly. Before finalizing an outcome, Jig refreshes the branch lease; the shared cleanup boundary revalidates that exact owner again before every inspection and removal step and cancels in-flight Git cleanup if renewal loses ownership. A failed authority refresh, post-start cancellation, unconfirmed push, dirty or locally advanced failed checkout, or cleanup failure retains the checkout; the action reports `worktree_retained: true` and requires attention. Such side-effectful attention consumes the workflow tick, so Jig does not start another PR from the same snapshot. Acknowledgement clears the attention alert, but a retained PR worktree continues to block that workflow until the operator removes the reported path, matching isolated-task backpressure and bounding retained history. Passive `exhausted_attempt` attention may still allow another eligible PR to be considered.

`max_attempts` and `backoff_seconds` apply to workflows that maintain per-item attempt records, currently `pr_manager`. A repair attempt records both the GitHub head it observed and the final head it pushed, so a temporarily lagging snapshot matches the same attempt generation instead of resetting its budget. Once worker execution begins, each `codex_task` schedule occurrence is run at most once; a failed occurrence is recorded for inspection and is not retried automatically. Dispatch JSON keeps its two attention sources separate: `needs_attention_count` counts scheduled occurrences with ambiguous side effects that require `acknowledge-occurrence`, while `exhausted_attempt_count` counts per-item retry records that require `clear-attempt`; retry exhaustion does not also create a scheduled-occurrence alert, and either source makes dispatch status `needs_attention`. `clear-attempt` accepts the exact workflow and item keys reported in attempt state even after that workflow is removed or renamed. If a due occurrence cannot acquire execution authority, dispatch reports `status: "deferred"` with an additive `deferred_count`. A held workflow lease causes the new claim to be abandoned; an overlapping live occurrence remains the durable authority and prevents the new claim from being published. For schema-version-1 compatibility, `skipped_count` remains the broad count of due occurrences that were not executed and therefore includes deferrals, retryable pre-execution failures, and already-recorded occurrences; `deferred_count` identifies the authority-contention subset. Deferral and pre-execution failure are observations of that dispatch attempt, not durable occurrence state, so later `loop status` output does not preserve them. `loop tick`, `loop dispatch`, and `loop run` return a nonzero process status when their JSON result reports `ok: false`, including `needs_attention`. `loop status` is diagnostic and continues returning process status zero when it can produce its report, even when the report's `ok` field is false. `loop status --workflow` scopes workflows, leases, attempts, attempt-attention sections, and occurrences to that workflow. Tick/run idleness and attention remain machine-global even when `--workflow` selects one workflow, so attention or an exhausted attempt owned by another workflow keeps those execution commands unsuccessful until its corresponding acknowledgement or `clear-attempt` repair resolves it.

PR-manager reply idempotency is scoped to the identity authenticated in `gh`: Jig accepts its marker only when GitHub reports `viewerDidAuthor` for that review comment. This direct authorship fact works without assuming that the authentication principal is a user or that the comment still has a non-null author. Keep a stable automation identity across retries. Changing identities can produce one reply from the new identity because trusting another author's predictable marker would let a contributor suppress the managed reply. Thread resolution does not depend on viewer identity or comment-history access.

Loop workflow JSON reports the original setting as `codex_home_configured`. PR-manager repair-attempt actions include the canonical directory selected for the worker as `codex_home_resolved`; actions that do not attempt a repair omit the field. An action's `worker` evidence also includes `codex_home_resolved`; worker receipts written by earlier runtimes may omit it. In repair-attempt actions and worker evidence, a `null` value means the process inherits ambient `CODEX_HOME`. For Codex workers, a `codex_task` action's `output` contains the authoritative last-message result. Provider stdout is diagnostic transcript data and is exposed separately as `provider_stdout` or the worker evidence's `provider_stdout_preview`, with additive truncation flags.

The loop does not route automation through the interactive Codex picker. `JIG_CODEX_BIN` selects the executable for both interactive launches and unattended workers; worker timeouts, structured output, process cleanup, and worker evidence remain owned by the shared worker runner.

## `agent_tooling` Shape

The default rendered config declares the Jig Codex skills marketplace:

```toml
[[agent_tooling.codex.marketplaces]]
id = "jig-skills"
source = "bpcakes/jig-skills"
plugins = [
  "jig-rust@jig-skills",
  "jig-swift@jig-skills",
  "jig-typescript@jig-skills",
]
```

Jig Codex skills are optional Codex plugin bundles used by agents working in generated Jig repos; the default marketplace source is `bpcakes/jig-skills`.

Apply a skill only when it serves the requested task. Skill installation does not
require run-history inspection or a full test suite. Generated
`AGENTS.md` guides task-appropriate validation; the separate skills repository owns
the plugin instructions.

Use `scripts/jig doctor` as the first readiness check for a repo. It reports runtime/contract compatibility, `.jig.toml` validity, required command executables, agent skills, proxy status, vault status, and the next setup command. Setup that needs a human-chosen secret, currently `vault init`, is an optional check with `operator_only: true` whose fix appears in top-level `operator_setup`; it never becomes `next_step`, `next_issue`, `next_required_step`, or `optional_setup`. Raw configured command bodies are always redacted because arguments may contain credentials. Fresh SQLx-enabled scaffolds use a direct `sqlx prepare` command so a trusted CLI can be capability-probed. For recognizable direct `sqlx`, `cargo-sqlx sqlx`, and Cargo-dispatched forms, doctor honors literal long or `-D` database-URL flags, then the effective command-prefix environment reaching the executable, then the captured environment and nearest dotenv file in a proven literal repo-contained cwd. Prefix analysis is ordered: `env -i`, `env -u DATABASE_URL`, and `exec -c` remove earlier assignments, while a later literal `env DATABASE_URL=...` can restore one. External `env` assignment operands follow `env` grammar rather than Bash identifier grammar, so names such as `FOO.BAR` do not get mistaken for executables. Recognized literal external `env`, `nohup`, and external `time` chains are reported in execution order, with every wrapper and terminal target checked under the lookup context that applies at that stage. Bash `command`, `exec`, and `builtin` remain shell syntax, as does bare keyword `time`; unsupported or dynamic wrapper targets retain any known external wrapper checks while the unresolved portion stays visibly unverified. Quoted or escaped heredoc delimiters make their bodies inert for this analysis. Expansion-capable heredocs containing command substitution, command substitutions hidden in arguments or redirections, ambiguous control flow, redirects, cwd or environment mutation, unsupported wrapper options, `env -S` / `--split-string`, and alternate wrapper search paths are visible as present but unverified and point to the authoritative `scripts/jig check sqlx` gate. Prior `hash`, `enable`, and active `trap` mutations also taint later dispatch. Inherited `BASH_ENV`, `ENV`, `CDPATH`, or exported Bash functions make the whole configured command unverified while retaining any literal wrapper and executable presence rows doctor can still prove. Ambiguity never becomes the “No external executable required” pass; JSON uses `present: null` without exposing the command payload. Capability probing is stricter than executable presence: doctor only executes a bare `sqlx` or `cargo-sqlx` found through a trusted absolute PATH entry outside the repository. A literal command-local `PATH` is resolved with the repository root as the command cwd, including relative and empty entries, but those cwd-sensitive entries are never trusted for a SQLx capability probe. Dynamic, cleared, alternate, or persistently mutated lookup state is reported with JSON `present: null`; doctor neither substitutes the captured ambient path nor probes through that boundary. An explicit executable path remains independently checkable after such a mutation. A `cargo sqlx` dispatcher remains present but unverified because Cargo aliases, included configuration, home overrides, or a PATH wrapper can change what the real command runs. Explicit, relative, repo-local, symlink-mediated, identity-ambiguous, or inherited-shell-state-sensitive executables are likewise presence-only. Authorized probes run in a bounded process tree with an isolated home/temp directory and scrubbed environment, never the repository command's ambient credentials. The PostgreSQL probe treats only one driver-specific diagnostic line containing the synthetic sentinel, the `sslmode` option, and an invalid-value error as proof of support; unrelated output cannot produce a compatible result. On Unix, one serialized signal owner covers every external check in a doctor invocation: SQLx capability probes, the configured Codex marketplace-support probe, and the launcher-backed proxy diagnostic in either feature mode. Its mutex guard remains held through process-tree retirement, handler restoration, and restored-signal redelivery. A clean retirement permits a later invocation in the same process with a fresh generation; unsafe handler, generation, or quiescence retirement permanently poisons later sessions, and a recorded termination request always redelivers after safe restoration or exits fail-closed with its conventional signal status. Ctrl-C cancels and reaps the exact active tree before the original signal behavior is restored and redelivered, and a retained cancellation prevents later check families from starting. Codex probe output uses the ordinary 16 KiB-per-stream diagnostic bound and a finite timeout. Jig removes Bash startup, option, trace, and exported-function controls from that owned capability child while preserving ordinary Codex/authentication environment. Proxy-list stdout is capped separately at 8 MiB so every valid 4 MiB route-state document plus its status envelope remains representable, while diagnostic stderr retains the 16 KiB cap. A confidently detected missing SQLx driver still blocks readiness. No command, URL, credential, cwd, probe environment, or probe output is included in human or JSON reports. Use `scripts/jig agent doctor` when you only need to report whether the local Codex installation can use the configured marketplace and to show diagnostic plugin enablement flags. Human-readable output is the default. Pass `--json` for stable structured automation output. `agent doctor` exits nonzero until required setup is complete. The agent check requires Codex marketplace support and registered marketplace sources; plugin enablement is reported separately because the supported Codex bootstrap path is marketplace registration. Use `scripts/jig agent bootstrap` to run `codex plugin marketplace add` when exactly one marketplace is configured. If multiple marketplaces are configured, `agent bootstrap` requires `--marketplace <source>` so a repo cannot install several user-level Codex marketplaces by default. `agent bootstrap` mutates user-level Codex config, so it is intentionally separate from the project-owned `bootstrap_command`.

Doctor also treats inherited `SHELLOPTS`, `BASHOPTS`, `PS4`, and `BASH_XTRACEFD` as shell-state ambiguity. Exported Bash functions are recognized by their byte-exact environment keys, including non-UTF-8 names, so none of these controls can authorize a SQLx capability probe.

A syntactically plain leading `!` is part of Bash command-prefix grammar, so doctor keeps scanning later literal assignments such as `! DATABASE_URL=sqlite:... sqlx prepare`; quoted or escaped `!` remains an ordinary command word. If several supported termination signals arrive during one owned doctor subprocess, the first stays sticky for cancellation/result selection, every distinct signal is retained, and the restored dispositions receive them in deterministic first-then-remainder order only after the process tree is clean and the handlers are quiescent.

Omitting `agent_tooling`, `agent_tooling.codex`, or `agent_tooling.codex.marketplaces` uses the default Jig skills marketplace. Set `marketplaces = []` to opt out explicitly. In `agent doctor` output, `codex.available` is `true` or `false` when Codex is required, and `null` when the Codex probe is skipped because `marketplaces = []`.

For local development against a sibling checkout, either pass `--marketplace` or set `JIG_SKILLS_MARKETPLACE`. Explicit `--marketplace` wins over `JIG_SKILLS_MARKETPLACE`, and the env var wins over `.jig.toml`; both overrides affect only `agent bootstrap`. Local path sources must be absolute or start with `./` or `../`; they are resolved from the repo root before Codex is invoked, and missing local paths fail before mutating Codex config. Bare `owner/repo` values are treated as marketplace shorthands, not local paths.

```sh
scripts/jig agent bootstrap --marketplace ../jig-skills
JIG_SKILLS_MARKETPLACE=../jig-skills scripts/jig agent bootstrap
```

## Codex Homes

Use `scripts/jig codex homes` to list `~/.codex`, `~/.codex-*`, and a configured current home outside those conventional paths, together with the account authenticated in each one. Jig queries `codex app-server` for account data instead of reading `auth.json`; add `--usage` to fetch every current rate-limit bucket, including the durations and reset times reported by Codex. Inspections are bounded and use a rolling pool of four homes. Human terminal runs show inspection progress on stderr; `--json` keeps that progress disabled. A logged-out home is reported as account status rather than an inspection or usage failure. For a logged-in account, unavailable requested usage keeps the observed account while making the report partial. Pass `--json` for the runtime-owned schema described in [Public Contract](./public-contract.md).

Use `scripts/jig codex launch [HOME]` to launch Codex with the selected directory as `CODEX_HOME`. A home can be a discovered name such as `codex-1`, an absolute path, or a relative path. Bare names are home names, not relative paths: `work` resolves as `~/.codex-work` or an exact discovered home name, and never as `./work`. Spell a relative directory explicitly as `./work`. The aliases `codex` and `default` both select `~/.codex`. Explicit absolute, relative, and `~/...` paths are resolved directly without scanning discovered homes.

Use `scripts/jig codex resume SESSION_ID` when the session's home is unknown. Jig validates the UUID, queries every discovered home concurrently with Codex app-server `thread/read` without loading turns, reports lookup progress on an interactive terminal, and launches `codex resume SESSION_ID` with the single matching directory as `CODEX_HOME`. A missing session reports every checked home and any inspection or discovery failures. A session found in multiple homes—possible after copying a home—is ambiguous and requires `--home HOME`. Jig also requires `--home` when one home matches but another discovered home could not be inspected or home enumeration was incomplete, because automatic lookup cannot prove the match is unique. A candidate that disappeared or was already a dangling symlink cannot contain the session and therefore remains a warning without blocking a unique match. The `--home` option bypasses app-server lookup for a non-conventional home or one whose app-server is currently unavailable; the directory itself must exist. Arguments after `--` are forwarded to `codex resume` without shell parsing. Add `--dry-run` to inspect the resolved launch; `--json` is accepted only with `--dry-run` and suppresses terminal progress.

With no home, Jig opens a full-screen picker immediately after directory discovery. Every home is usable at once while account and usage details load through `codex app-server` in a four-worker background pool. Use arrows or `j`/`k` to move, `/` to search names, paths, account emails, plans, and states, Ctrl-U to clear the search, Home/End or Page Up/Page Down for larger lists, and Enter to launch the highlighted exact path—even if its usage is still loading. Search results prioritize home-name matches before account metadata and shared absolute-path prefixes. Tab focuses the selected-home pane so the same movement and page keys scroll long, wrapped usage details; Tab returns to the home list. Click a home to select it, double-click to launch it, and use the wheel to move through the homes or scroll the details under the pointer. Once inspection finishes, `r` inspects every home again without reopening the picker; each home keeps its previous sample, marked with a spinner, until the new one arrives. The list sits above the selected-home pane, sized to its rows, whenever that leaves the pane room to show a home without scrolling. Terminals too short for that sit the two panes side by side from 120 columns, and terminals too short for both show one pane at a time, with Tab switching between them. Escape leaves search first and cancels on the next press; `q` or Ctrl-C also cancels. The detail pane shows the exact display path, account, plan, all returned usage buckets and windows, reset timing, and inspection errors. Codex usage windows are labeled from their reported duration, including `5h` and `weekly` for the known limits. Non-interactive callers must provide a home or use `--auto` (see [Automatic home selection](#automatic-home-selection)). Use `--dry-run` to inspect the resolved launch, and place Codex arguments after `--` so Jig forwards them without shell parsing. Human dry-run output replaces terminal-control characters and warns when that makes its displayed shell command differ from the exact launch; use `--json` when exact values are required:

```sh
scripts/jig codex homes --usage
scripts/jig codex launch codex-1
scripts/jig codex launch codex-work -- --profile deep-review --search
scripts/jig codex launch ~/.codex-2 --dry-run -- --search
scripts/jig codex resume 019fe6e4-972f-7392-aaf3-58cb652a4e20 -- --search
scripts/jig codex resume 019fe6e4-972f-7392-aaf3-58cb652a4e20 --home codex-work
```

The picker keeps each inspected account email visible at every supported layout width. Each subscription window gets a usage meter with its used percentage beside it: the fill is the quota used so far, a shaded or dashed continuation shows where the sampled pace ends up at reset, and a tick marks how far into the window the sample was taken, so a fill that passes the tick is ahead of pace. Wide lists give each home one row with both windows and a linear **at current pace** outcome for the window that fares worst, labeled with that window (for example `wk out ~1.9d early`); medium widths give each window its own line and outcome, and the narrowest list shows the busiest window's meter beside the outcome. The selected-home pane shows a large meter per window, its used quota and reset, and its pace, then the account and the home's name, path, and configuration. Truecolor terminals get smooth green-to-red meters; 256-color and 16-color terminals get the nearest colors, and `NO_COLOR` keeps the glyphs and text without color. The focused pane has an accent border, and the footer's key hints drop the least important first on narrow terminals. It derives elapsed time from the server-reported reset and window duration, then projects the observed used percentage across the complete window. The calculation is fixed to the time that usage was inspected, so navigation or a later redraw cannot change the result without a new sample; reset countdowns, sample ages, stale labels, and recommendations continue to refresh while the picker remains open. The selected-home details show the sample's age and that `r` takes a new one. After 15 minutes—or as soon as any contributing usage window resets—sampled remaining quota and projections become muted and explicitly `stale`, and stale samples no longer receive the `◆` recommendation marker. A projection appears as the approximate percentage left at reset, how early the quota is expected to run out, or an explicit exhausted state. Values at or above 100% are exhausted; sub-minute reset countdowns and overruns are shown as `<1m` instead of zero minutes.

`◆` marks the visible inspected account with the best projected outcome, and `●` marks the current home: the most percentage headroom, or the least percentage overrun when every complete projection runs out early. The unfiltered list never reorders while inspection results arrive; an active search can gain or rerank matches when newly inspected account details match the filter. Only the Codex bucket is eligible for recommendation; when it is absent, the first returned generic bucket may still supply the presentation-only remaining and projection values. When Codex returns multiple active windows, the tightest complete percentage projection determines that account's recommendation score regardless of window duration. A timed window with zero usage projects 100% headroom immediately. A nonzero window still in the first 10% of its duration shows its current remaining quota with a `collecting` label and remains unranked. If another window has a complete projection, that projection remains visible with a `partial` label; a sibling with missing timing also makes a complete projection partial. Exhausted accounts are also unranked. A window with no projectable sibling is shown as unavailable. This is a pace indicator from a point-in-time usage sample, not a guarantee about future consumption.

A fleet-capacity panel above the home list also answers a collective question: at the estimated aggregate pace, with work moved freely between the participating accounts, does the modeled pool reach a period in which no account can accept work before quota becomes available again? The forecast counts distinct quota pools rather than home directories, always covers every discovered home rather than the current search results, and reports its own coverage: `All accounts 3/3` only when every discovered home contributed, `Fleet partial 2/3` with the excluded reasons named in the fleet panel otherwise. The result is `no gap projected through <horizon>`, `gap risk in ~<time>; capacity returns in ~<time>`, `all accounts blocked`, `collecting`, or an explicit `Fleet unavailable` reason. A window still inside its warmup withholds a consumption forecast, but it never hides quota that is already gone: a pool with an exhausted window is still reported as blocked, with the reported reset that ends the block, and the fleet panel notes that pace evidence is still collecting. A warming pace is never used to conclude that an account is exhausted, because that is the estimate warmup withholds. Samples taken at slightly different times are carried forward to the newest one, and an account's windows advance together: while any of its windows blocks work, none of its allowances is spent, so a blocked account keeps whatever quota it still had when its blocking window resets. Its estimated pace still counts toward fleet demand. Refreshing with `r` updates the forecast as new samples arrive. It ages with the same 15-minute sample expiry as the per-account projection and then reads `fleet forecast stale · press r to refresh`.

The fleet panel shows a quota meter for each participating window, remaining pooled quota, estimated consumption per full window, and the number of usable account pools. The solid fill means used quota, and the shaded extension uses the same window-average pace as the forecast. Pooling accounts with staggered resets creates no shared elapsed-time tick. The meters use budgets aligned to the same forecast origin, count each quota pool once, and withhold the shaded estimate during warmup. An account is usable only when all its windows have quota; remaining quota in one dimension alone is not a promise that work can run. Short terminals collapse the panel to a slim meter and outcome while retaining the 46×12 minimum.

Press F1, press `?` outside search, or click the fleet panel to open the complete global forecast explanation at any supported terminal size. This view includes exclusions, limiting windows, the horizon, and every modeling assumption; use the arrows, Page Up/Down, Home/End, or the mouse wheel to read it. Escape closes it and restores the same home selection and search. Enter closes the explanation without launching a home; `r` can refresh its inputs and Ctrl-C cancels the picker.

The fleet panel lists the forecast's assumptions and exclusions, and they are assumptions rather than provider guarantees. Pace is the same **window-average** estimate the per-account projection uses—reported usage divided by elapsed window time—so it can lag a recent burst. Accounts are pooled only when they report the same plan and the same window layout. A provider whose plans span several quota sizes instead states the subscription bucket's quota tier, and that tier alone decides; mixed plans are refused as `mixed capacities need comparable quota weights`, and a plan that is missing or explicitly reported as unknown is excluded as `unknown plan capacity`, because the normalized inspection payload carries no absolute quota sizes to convert between capacities. Homes reporting the same account email are conservatively treated as one shared quota pool: the freshest sample governs, and if two homes disagree at the same observation second, that pool is withheld as `conflicting samples for one account` rather than decided by discovery order. Future resets repeat each reported window duration as a **periodic approximation**; only the next reset is server-reported. Banked resets are excluded from this scenario because Jig does not redeem them. A window its provider explicitly reports as not started, with no usage, counts as a full allowance whose period begins when modeled work first reaches it. Any other missing, null, or unreadable reset time or duration excludes that account from the forecast while leaving its known usage visible. Each account keeps a separate budget per quota window, an account can serve work only while every one of its windows has quota left, and a reset replaces that one window's allowance instead of accumulating unused quota or refreshing a sibling. The horizon is one longest participating window duration, and a very large discovered-home list can end in a stated forecast budget limit instead of a result. A gap is risk under this documented scenario—earliest reset spent first—and not proof that no allocation could avoid one. Only the provider's primary subscription bucket is pooled; model-specific and other allowances are not modeled. Nothing here promises that a running session migrates between homes, or that provider, model, credit, or concurrency limits are satisfied.

Codex `--profile` selects a configuration profile inside the chosen home; it does not select a separately authenticated account. Separate accounts require separate `CODEX_HOME` directories, which is why this command calls them homes rather than profiles. `CODEX_HOME` marks the current home and is replaced for the launched process. Set `JIG_CODEX_BIN` to override the `codex` executable during local testing or when it is installed at a nonstandard path. A real launch or resume cannot be combined with `--json`; `--json` is supported for `codex homes` and launch or resume dry runs.

Both the picker and `codex homes --usage` human output show quota remaining. Jig labels Codex windows whose reported durations are five hours and one week as `5h` and `weekly`, whether returned alone or together; unexpected durations show their duration without receiving a contradictory role. Other rate-limit buckets show their server-reported durations without imposing Codex-specific labels.

The selected Codex account details and `codex homes --usage` also show **Banked resets**: the available reset count reported by Codex. Zero means none are available; `unknown` means Codex did not provide a valid count. Refresh the picker with `r` to fetch the latest count. Automatic selection uses banked resets to break ties in current headroom. Jig does not redeem them, add them to available quota, or change the picker's pace-based recommendation.

## Claude Homes

After upgrading Jig in an existing repository, run `scripts/jig update --recopy` to refresh its generated launcher. Upgrading only the runtime leaves older launchers changing to the repository root before starting Claude; this also changes how relative HOME paths resolve. The refreshed launcher preserves the directory where you invoked it.

Use `scripts/jig claude homes` to list `~/.claude`, `~/.claude-*`, and the directory selected by `CLAUDE_CONFIG_DIR`, including a current directory outside those conventional locations. Symlink aliases are deduplicated within directory discovery. Discovery reads directory metadata only; it does not launch Claude, read credentials, or fetch account or usage data. Missing explicit overrides and unreadable candidates appear as warnings. An unset or empty `CLAUDE_CONFIG_DIR` selects `~/.claude` as current.

Use `scripts/jig claude launch [HOME]` to run Claude with a selected configuration home. Named alternate homes and explicit paths must already exist and set `CLAUDE_CONFIG_DIR`. `work` and `claude-work` resolve to `~/.claude-work`; `claude` and `default` select the native default by unsetting `CLAUDE_CONFIG_DIR`. Claude stores its global app configuration at `~/.claude.json` in that mode; setting the variable explicitly instead selects a `.claude.json` inside the chosen directory. Therefore an explicit `~/.claude` path sets the override, while the aliases preserve the native default. When the current override points to the default directory, listing and the picker show both modes; `[default config]` identifies the native mode. Exact discovered names are also accepted. Absolute paths, `~/...`, and explicit relative paths such as `./work` resolve directly without discovery. Bare names never select a same-named directory in the working directory. The native default is always listed and available in the picker, even before `~/.claude` exists; Claude creates its own configuration as needed on launch. Without HOME, an interactive terminal opens the same full-screen home picker as Codex: arrows or `j`/`k` move, `/` searches, Tab switches to the details pane, `r` refreshes usage, Enter launches, and Esc or `q` cancels; the mouse works as in the Codex picker. The Claude details pane shows the selected configuration mode and `CLAUDE_CONFIG_DIR`, then loads subscription limits in the background. The same quota and projection display as Codex shows five-hour and weekly remaining percentages and reset countdowns; available Sonnet/Opus windows and model-scoped weekly allowances such as Fable appear in the details pane. Enter can launch while inspection is loading or unavailable. The same fleet-capacity panel and forecast as Codex (see [Codex Homes](#codex-homes)) pools the five-hour and weekly windows of the `claude` subscription bucket across distinct accounts; Sonnet, Opus, and other model-scoped allowances stay per-account and outside the forecast. Accounts pool by the login's rate-limit tier rather than its `max` subscription type: different tiers are refused as mixed capacities, and a login that does not record its tier is excluded as `unknown plan capacity`. When the usage endpoint reports a subscription window with zero utilization and an explicitly null reset, the shape observed for an account that has not used that window since it last ended, Jig reports the window as not started and the forecast counts its full allowance. That endpoint behavior is undocumented; an omitted or unreadable reset keeps the account out of the forecast. Banked resets are a Codex concept and are not mentioned. Noninteractive and JSON callers must specify HOME or use `--auto` (see [Automatic home selection](#automatic-home-selection)).

```sh
mkdir -p ~/.claude-work
scripts/jig claude launch work -- auth login
scripts/jig claude homes
scripts/jig claude launch work
scripts/jig claude launch default -- --resume
scripts/jig claude launch work --dry-run --json -- --model sonnet
scripts/jig claude resume 2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f -- --fork-session
scripts/jig claude resume 2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f --home work
```

Arguments after `--` pass directly to Claude without shell parsing. A launch dry run reports `config_dir: null` when the variable will be unset, or its selected value otherwise. Launch preserves the caller's working directory, stdin, stdout, stderr, and remaining environment, and returns Claude's exit status. Existing environment-based authentication settings therefore still apply. Set `JIG_CLAUDE_BIN` to select another Claude executable. `--json` is supported for listing and launch dry runs; real launches reject it before starting Claude. Human dry runs warn when non-UTF-8 values or terminal controls make the display differ from the actual launch. Dry runs never create directories or start Claude. Home selection does not copy settings or credentials between accounts.

Use `scripts/jig claude resume SESSION_ID` when the session's home is unknown. Jig validates the UUID, looks in every discovered home for the session's transcript at `projects/*/SESSION_ID.jsonl`, reports lookup progress on an interactive terminal, and launches `claude --resume SESSION_ID` with the single matching home. The lookup only lists directories and checks file metadata; it does not start Claude, read credentials, or open transcripts. That layout is a Claude implementation detail rather than a stable public API. Launch preserves the working directory, so Claude resolves the session's project as `claude --resume` would there. A session in `~/.claude` resumes with the native default configuration, leaving `CLAUDE_CONFIG_DIR` unset, unless `CLAUDE_CONFIG_DIR` currently selects that directory, in which case the explicit override is kept; other homes set `CLAUDE_CONFIG_DIR`. A missing session reports every checked home and any lookup or discovery failures. A session found in multiple homes—possible after copying a home—is ambiguous and requires `--home HOME`. Jig also requires `--home` when one home matches but another discovered home could not be read or home enumeration was incomplete, because automatic lookup cannot prove the match is unique. A candidate that is missing or is not a directory cannot contain the session and therefore remains a warning without blocking a unique match. The `--home` option skips the lookup and accepts the same names and paths as `claude launch`. Arguments after `--` are forwarded to Claude after `--resume SESSION_ID` without shell parsing. Add `--dry-run` to inspect the resolved launch; `--json` is accepted only with `--dry-run` and suppresses terminal progress.

Use `scripts/jig claude homes --usage` (or add `--json`) for a one-shot usage report without opening the picker. Plain `homes`, explicit-home launches, and explicit-home dry runs do not read credentials or fetch limits. Usage inspection reads each home's saved Claude subscription login from the macOS Keychain or `.credentials.json`, reads the signed-in account's email from the `.claude.json` Claude keeps for that home (`~/.claude.json` for the native default), then makes a read-only request to `https://api.anthropic.com/api/oauth/usage`, the endpoint used by Claude Code's `/usage`. The `claude` bucket reports the login's rate-limit tier as `capacity_tier`, such as `default_claude_max_20x`, or `null` when the login does not record one, because the account's `max` subscription type spans several quota sizes. Its five-hour or weekly window carries `"started": false` when the endpoint reports zero utilization with an explicitly null reset. This endpoint and credential layout are implementation details, not a stable public API; unsupported responses produce an unavailable message. API-key and third-party-provider limits are not subscription limits.

On macOS, the interactive picker first tries noninteractive Keychain access with system dialogs disabled, then may request permission through Apple's `/usr/bin/security` tool. That request is cancellable and times out after 30 seconds. “Always Allow” grants access to that system tool, whose code identity stays stable across Jig rebuilds and upgrades. A replaced credential item or changed Keychain access policy may require permission again. Older Jig versions could unexpectedly prompt as `jig` during the initial check; their ad-hoc code identity changes with builds, invalidating earlier approvals. Use an explicit home, such as `jig claude launch default` or `jig claude launch work`, to skip the picker's usage inspection and its permission requests. `homes --usage` and `launch --auto` read through the same tool but never wait on its dialog: a read with permission already granted returns at once, and one still waiting after two seconds is abandoned, so a dialog may appear briefly. That home's usage is then unknown until you allow access from the picker, and each such home can use up to two seconds of `--auto`'s 10-second inspection deadline. If the tool reports a missing item, Jig checks its attributes again with dialogs disabled to confirm absence. If the Keychain item is absent, the home's `.credentials.json` determines both the login and any sign-in error. If `/usr/bin/security` is missing or reports that the session cannot show a dialog, Jig uses a file login that is valid for usage inspection. Otherwise it reports the tool or Keychain problem. A timeout, a declined dialog, or a transient inspection failure leaves usage unknown because a later launch may still read a different Keychain login. A session without desktop access, such as SSH, cannot show the permission dialog or unlock a locked login Keychain. Unlocking and permission are separate: run `security unlock-keychain` in that session to unlock the Keychain, which is usually enough because Claude Code saves its logins through `/usr/bin/security`; an item that does not yet allow that tool still needs “Always Allow” from the picker in a desktop session.

Credentials stay in memory and are not included in reports, logs, or receipts; Jig never refreshes tokens, starts a Claude session, or rewrites authentication or settings. An expired login must be refreshed by Claude. Ambient authentication or credential-storage overrides produce an unavailable result rather than attributing another login to a home. Requests have a five-second timeout, do not follow redirects, and do not retry on rate limiting. A failed home remains launchable and makes the report `partial`, with unknown usage instead of a zero estimate. Reopen the picker to fetch a new snapshot.

Claude documents [`CLAUDE_CONFIG_DIR`](https://code.claude.com/docs/en/env-vars) as its configuration-directory override. This launcher provides home selection; `scripts/jig claude resume SESSION_ID` finds the home that holds a conversation, and Claude's own `--resume` and `--continue` options can still be forwarded to a selected home.

## Antigravity homes

`jig agy launch` opens the shared home picker. `default` launches the native Antigravity login in `~/.gemini`. For a separate login, select an existing `~/.config/agy-profiles/NAME` or `~/.gemini-NAME` directory. Jig also accepts absolute paths, `~/…`, and explicit relative paths such as `./profile`. Aliases of the same file-login directory share one entry, including Linux bind mounts. If a bare name identifies two different directories, pass the path. Jig reserves `default` and `agy` for the native login. Alternate profiles named `default`, `agy`, or `~` are listed by explicit path. The listed path selects the same login mode, including when a named profile and the native home share a symlink target. Entries under `~/.config/agy-profiles/` use file login even when the profiles directory points to `$HOME`. If the selected directory is removed or replaced, rerun selection to inspect the new profile. A missing native home is available for first launch. A dangling native symlink produces a warning and is excluded from selection. Set `JIG_AGY_BIN` to select the Antigravity executable.

```sh
mkdir -p -m 700 ~/.config/agy-profiles/work
jig agy launch work                    # sign in through agy on first use
jig agy homes --usage
jig agy launch --auto --dry-run --json
jig agy launch work -- -p "Review the changes"
jig agy resume SESSION_ID --home work
```

Jig discovers directories without reading credentials. Alternate launches use `--gemini_dir=<absolute root>`, `--app_data_dir=antigravity-cli`, and `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`. On Unix, agy treats a backslash in a profile argument as a directory separator. Jig checks the canonical path passed for a file login and the native home path used for the default login. Antigravity owns the credential file in that profile. Use Jig's HOME argument to select the profile for both inspection and launch. Jig reserves the native `gemini_dir` and `app_data_dir` routing flags, including their hyphenated ACP aliases. Arguments belonging to an MCP server after `mcp add NAME -- COMMAND` pass through unchanged. The native default keeps the caller's authentication environment. Jig removes `ANTIGRAVITY_GEMINI_DIR` and `ANTIGRAVITY_APP_DATA_DIR` from its child processes because Antigravity subcommands interpret them inconsistently. The launch inherits the invocation directory and terminal. Arguments after `--` retain their native boundaries.

Alternate launches check for agy 1.5.16 or later, which supports forced file login. Quota inspection requires agy 1.5.22 or later. Jig reads quotas with `agy usage --json` and disables native auto-updates for those probes. The picker loads it in the background. You can select a profile while quota is unavailable. Before launch, the picker waits for the inspection worker to stop and reports an error if cleanup fails. `--auto` compares the most constrained window across all reported model pools, including Gemini and third-party models. When `AGY_ADC_AUTH`, `GEMINI_API_KEY`, or `AGY_LLM_GATEWAY_URL` is nonempty, the picker and `homes --usage` report per-profile quota as unavailable and skip quota probes. You can still select a home in the picker or pass HOME explicitly. Automatic selection requires all three overrides to be unset or empty. A full window with an epoch-zero reset has yet to start. A missing or null reset leaves the reset time unknown and the reported balance eligible for comparison. Count-based windows show the remaining amount. When an active window supplies only a count, Jig lacks the percentage needed to compare that home for `--auto`. A pool with only disabled windows has no usable quota reading and makes the home ineligible. Signed-out accounts and unavailable or malformed readings are also ineligible. The usage command reports model pools and reset times. Account email and plan capacity are unknown, so a fleet forecast can be unavailable.

`jig agy resume SESSION_ID` finds the local conversation by checking for `SESSION_ID.db` and legacy `SESSION_ID.pb` files in each profile’s `antigravity-cli/conversations` directory. Two formats in the same profile count as one match. Matches in multiple profiles or incomplete coverage require `--home`. Before returning a unique match, Jig rechecks each profile directory and the presence of both conversation files. If either changed, it asks for an explicit home. Immediately before launching, automatic resume checks that the selected home still contains the UUID and that it is still the only match among the homes it searched. For an alternate home, this check runs after the agy version probe. Jig passes the normalized UUID to `agy --conversation`. Resume accepts session options such as `--model` and `-p`, and rejects competing conversation selectors, native subcommands, and enabled `--remote-agent` or `--hub` modes. Use `jig agy launch HOME -- --remote-agent` for a remote session. Use `--home` for directories outside discovery. Both launch and resume accept `--dry-run --json`. Refresh an existing repository's generated launcher with `scripts/jig update --recopy` after upgrading its runtime.

## Automatic home selection

Use `jig codex launch --auto`, `jig claude launch --auto`, or `jig agy launch --auto` to select a home
without a picker, login, or waiting on a Keychain prompt. `--auto` conflicts
with an explicit HOME. Choose only among homes you are willing to use for the
task: this first version considers every discovered home, including the current
override.

```sh
jig codex launch --auto
jig codex launch --auto -- exec --json "Review the changes"
jig claude launch --auto -- -p "Review the changes" --output-format json
jig codex launch --auto --dry-run --json
jig claude launch --auto --dry-run --json
```

The `headroom` strategy scores each home by its lowest remaining percentage
across **all returned quota windows**, then chooses the highest score. For
example, a home with 90% five-hour and 10% weekly remaining loses to one with
55% five-hour and 60% weekly remaining. Equal headroom favors the home with more
banked resets; unknown counts earn no bonus and tie with zero. Remaining ties
use discovery order, independently of inspection completion order. A home with
more resets still loses to one with higher current headroom, and banked resets
never make an exhausted or otherwise ineligible home eligible. Claude does not
report banked resets, so its ties continue to use discovery order.
Percentages compare relative quota, not token
capacity across different plans. This differs from the picker's recommendation,
which projects past consumption through the reset time.

Jig conservatively includes additional model-specific buckets. Claude's
`limits[]` rows with `kind: "weekly_scoped"`, including Fable, appear in usage
reports and participate even when the model ID is absent or `is_active` is false.
Forwarded model/profile/configuration arguments remain opaque; this version does
not restrict quota scoring to the requested model. An exhausted Fable allowance
can therefore exclude a home even for a Sonnet request.

A candidate needs an observed account, a primary subscription bucket, and valid
usage for every returned window. Missing or null durations and reset times retain
the reported usage. A supplied duration must be valid; a supplied reset must be
valid and in the future. When both are known, the implied window start must not
be in the future. Signed-out,
exhausted, unavailable, malformed, and reset-expired samples are ineligible.
Malformed Claude windows retain an invalid marker alongside valid quotas, so
usage remains visible even when a home cannot be selected automatically. Inspection
uses a 10-second cooperative deadline; owned subprocess cleanup completes before
handoff. A successful candidate may still be selected when other inspections
fail or time out. Dry-run output marks that decision `partial`. No eligible
candidate fails with exit status 1 instead of falling back or prompting.

Automatic dry runs fetch usage (Codex starts inspection app-servers) but never
start an agent session. `--dry-run --json` adds a `selection` decision to the
usual launch preview, including candidate reason codes, timestamps, remaining
quota, banked reset counts, tie-breaker order, limiting windows, coverage, and the selected index. See the
[public contract](public-contract.md) for details. Explicit-home dry runs and
launches retain their existing behavior and do not inspect usage.

During a real launch, stdin, stdout, stderr, working directory, native argument
boundaries, and child status retain their normal launcher behavior. Jig prints
no selection preamble into the child's output. Use provider arguments after
`--` for unattended execution; `--auto` only makes Jig's selection prompt-free.
Known ambient authentication overrides prevent per-home subscription selection;
pass HOME explicitly when deliberately using those overrides. Forwarded options
that change authentication/provider configuration are not evaluated by selection.

For new sessions, an interactive shell alias can be convenient:

```sh
alias codex='jig codex launch --auto --'
alias claude='jig claude launch --auto --'
alias agy='jig agy launch --auto --'
```

Use a globally installed `jig` on PATH. Agent subprocesses should invoke Jig
explicitly because they generally do not inherit shell aliases. This is not a
complete replacement for every native subcommand: use a fixed home for login,
logout, configuration changes, and continue/resume, or use `jig codex resume ID`,
`jig claude resume ID`, or `jig agy resume ID` to find the owning home. A wrapper
executable must set the corresponding `JIG_CODEX_BIN`, `JIG_CLAUDE_BIN`, or
`JIG_AGY_BIN` to the real binary to prevent recursion.
Automatic selection does not retry a started session, reserve capacity for
concurrent launches, or cache usage between invocations.

## `work` Shape

Contract v9 has no `work` block: `.jig.toml` rejects it, and `jig update`
moves `receipt_metadata = ["beads"]` to `[repository] tracker = "beads"`, drops
the rest, and reports what it dropped. Through contract v8 the block is still
parsed and validated strictly. Their execution-authority digest stays unchanged
unless `iteration_profile` was set or `refinements` was nonempty: those retired
values no longer enter execution authority. `receipt_metadata` keeps working,
while `tracker` is only validated. `checks` and `gates` still define the default
check profile for legacy contract v2–v5 repositories and adoption's gate
preview. `iteration_profile` and `refinements` are accepted with any value but
ignored, never enter execution authority, and are dropped by `jig update`. See
[Removed Work Commands](public-contract.md#removed-work-commands) for the
command-level compatibility rules.

### Focused Rust checks

`work.iteration_profile` is accepted for compatibility but ignored; it selected
the profile for the removed `work check --phase iteration`. `jig update` drops it.

Contract-v8-or-later repositories may declare the opt-in, versioned
`rust_nextest_v1` runner. The following action uses ordinary target execution,
supervision, and run history, but permits typed focus:

```toml
[[repository.actions]]
target = { component = "api", action = "test-focused" }
intent = "check"
effects = ["read_only", "process"]
runner = { kind = "rust_nextest_v1", configuration = { workspace_manifest = "Cargo.toml", focused = true } }
arguments = { focus = { type = "rust_focus_v1" } }

[[repository.profiles]]
id = "focused"
targets = [{ component = "api", action = "test-focused" }]
```

The referenced component must already exist. Regenerate the resolved manifest
through the normal update workflow after changing authored configuration.
Existing shell/argv actions are not reinterpreted. This runner has no legacy
tool aliases and requires whole-repository input authority. A fixed full action
uses `focused = false` (the default) and no argument declarations; it cannot
accept focus. Omitting focus on a focused action also runs its broad workspace
scope. Keep the full-suite action in the verification profile.

Read-only Cargo actions can separately opt into
[Cargo resource coordination](cargo-resource-coordination.md). Resource claims
control scheduling across Jig processes; they do not add evidence dependencies
or change the selected test scope.

Authored generic browser checks can opt into the strict fieldless
`playwright_servers_v1` resource policy when they follow the generated Playwright
environment contract. This coordinates individual owned loopback endpoints,
preserves external-URL mode, and leaves distinct port pairs concurrent. No
generated action or CI job is automatically enrolled. See
[browser endpoint coordination](browser-resource-coordination.md).

```sh
scripts/jig run api:test-focused --explain \
  --arg 'api:test-focused:focus={"kind":"explicit","packages":["example-api@0.1.0"],"targets":[{"kind":"lib"}],"filter":"test(example)"}'
```

Supply the focus JSON as the action's declared `focus` argument, through
`--arg TARGET:focus=JSON`. Explicit selections
require 1–32 exact `name@version` workspace package selectors and at most 32
target selectors (`lib`, or named `bin`, `test`, `example`, `bench`). Empty targets means
all targets in the selected packages. Names and flags are validated and lowered
to whole argv positions, never shell fragments. A library selection includes
`--package` and `--lib`, without `--workspace`; a runtime filter alone is not
treated as compilation narrowing. Explicit target selection checks existence and
kind, independently of Cargo's default `test` participation flag; examples or
libraries marked `test = false` can still be explicitly selected. Each JSON
focus is bounded to 65,536 bytes.

Runner configuration additionally accepts `context`, `cargo_profile`, and
`nextest_profile`. Context contains metadata format 1, optional Cargo target
platform, explicit `features`, `no_default_features`, `all_features`, `locked`,
and `offline`; defaults retain default features with locked/offline enabled.
An explicit focus may override features with a `features` object containing
the three feature-policy fields. All-features cannot combine with explicit
features or no-default-features. Cargo build profile and Nextest test profile
remain distinct. Metadata acquisition uses the same feature/platform/network
context as the prepared execution, with a 30-second and 16-MiB capture bound.
Discovery always adds `--locked` to keep planning and previews read-only, even
when execution permits lock updates with `locked = false`. A missing or outdated
lockfile rejects explicit focus or produces broad automatic fallback without
creating or rewriting the lock; prepare the lockfile separately before retrying.
Raw Cargo package IDs and absolute manifest paths remain in memory; only
validated portable selectors enter plans and run history.

Automatic focus compares all current changes against the merge base with the
default branch (the empty tree before the first commit), the same base native
checks use. It rejects the removed `plan_id` field. It uses
conservative Cargo package and reverse-consumer ownership, never inferred test
names. Missing comparison,
metadata, or ownership broadens to the declared workspace invocation with a
reason. Named features retain narrowed scope only when each is qualified by a
package still selected. Unqualified features or features owned outside the
selection conservatively retain workspace scope, preserving the feature policy.
An explicit Cargo target also retains workspace scope for automatic focus:
target-filtered metadata alone cannot prove dependencies built for the host,
such as a procedural macro's platform-specific dependencies. This fallback
reports `UnsupportedContext`; it does not change the configured execution
target or reject explicit user-selected package/target focus.
Automatic requests on unsupported custom runners retain their configured
default check with an explicit fallback report. Explicit unprovable selections
are rejected; run the configured full check to recover. Changing a filter,
feature policy, or comparison changes invocation authority.

Nextest runs with `--no-tests=fail`. Zero matching tests produces failed
`empty_selection` evidence, not a behavioral pass. Ordinary source/config
revalidation, cancellation, deadlines, output limits, and failure recording
still apply. Repositories must upgrade their runtime before adopting the new
runner/argument tags: unsupported runtimes reject them rather than execute a
silently weakened check. Existing string arguments and old run records retain
their meaning. Probe CLI help before sending focus
arguments to an older endpoint.

### Legacy Beads tracker configuration

Contracts through version 8 still accept and validate this legacy declaration
for configuration compatibility. Jig no longer reads Beads task snapshots, and
Doctor does not inspect their exports or report a tracker check:

```toml
[work.tracker]
kind = "beads"
workspace_id = "01ARZ3NDEKTSV4RRFFQ69G5FAV"
export = "manual"
manual_export_guidance = "Run the repository's documented Beads export step."
```

`workspace_id` must be a canonical uppercase ULID. The tracker root remains
fixed at `.beads/`, and `export` defaults to its only accepted value, `manual`.
Tracker kind, workspace identity, and export policy remain in these legacy
contracts' execution authority; changing only the bounded compatibility text
in `manual_export_guidance` preserves the contract digest. These accepted
settings do not select or validate an export, read issues, or mutate Beads data.

Tracker state ownership is a separate declaration: through contract v8,
`[work] receipt_metadata = ["beads"]` excludes `.beads/` from source identity.
Contract v9 rejects `[work]` and uses `[repository] tracker = "beads"` for that
ownership. Refreshes to v9 migrate the receipt metadata declaration and report
dropped work settings, including `[work.tracker]`. Use the repository's Beads
workflow to inspect and export tasks; see [Tracker state](public-contract.md#tracker-state).

### Gates

```toml
[[work.gates]]
id = "verify"
kind = "evidence"
profile = "verify"
conclusion = "success"
```

Gate declarations are still parsed and validated, but no command evaluates
them as completion policy. An `evidence` gate names exactly one canonical
`target = "api:test"` or checked-in `profile = "verify"`; `conclusion` currently
accepts only `success` and defaults to it. Contract-v6 repositories generate a
single gate for their default verification profile. Legacy `kind: check` gates
must reference no-argument execution tools declared in `.agent/jig-contract.json`.
Check gates may also declare repository-relative `paths` and `paths_ignore`
globs and `reuse` on contract version 5 or later; these fields remain accepted
but no longer select or reuse evidence.

For compatibility, older repos may still use `work.checks`; Jig backfills entries that are not already declared in `work.gates` as required `kind: check` gates with generated IDs. When a tool is declared in both places, the explicit `work.gates` entry is authoritative. On legacy contract v2–v5 repositories these checks and gates define the default check profile used by bare `scripts/jig check`.

Generated v6 profiles include applicable SQLx, sqlc, schema, language, frontend, and contract targets. Generated legacy repositories continue to emit the corresponding tool gates such as `jig.sqlx_check`, `jig.schema_check`, and `jig.schema_dump`. The legacy catalog's derived default verification profile excludes the one known effectful historical gate, `jig.schema_dump`, instead of making it part of bare `jig check`. Any other configured legacy gate that is not a read-only check is rejected instead of being silently omitted.

`kind = "codex_review"` gates are still validated but never run; retired `[[work.refinements]]` entries are not validated. Review thresholds in `fail_on` and `severity` must name `critical`, `warning`, or `suggestion`, or the aliases `high`, `medium`, and `low`; `scope` must be `uncommitted`, `base:<ref>`, `base=<ref>`, `commit:<sha>`, or `commit=<sha>`.

## `frontend_apps` Shape

Each entry in `frontend_apps` must be an object:

```toml
[[frontend_apps]]
name = "frontend"
dir = "frontend"
coverage_threshold = 40
kind = "vite"
role = "spa"

[[frontend_apps]]
name = "admin-panel"
dir = "admin-panel"
coverage_threshold = 80
kind = "vite"
role = "admin"
```

`kind` records the frontend execution family (`vite` or `env-port`) while `role` records semantic scaffold/config metadata (`spa`, `admin`, or `astro`). New renders persist both fields. An explicit role is preserved. When role is omitted, `env-port` maps to Astro, the historical generated `admin` / `admin-panel` names map to the admin role, and other Vite apps map to SPA. Jig recovers an omitted kind from an exact same-name/same-directory `[[dev.apps]]` before applying those role defaults. During adoption, the dev script is authoritative: a direct Vite command yields Vite/SPA unless the historical admin name applies, a direct Astro command yields env-port/Astro, and every other server stays env-port/SPA even when Astro appears only as an incidental dependency.

The `rust-react` preset always generates a Batter-based Rust service runtime, regardless of frontend or database selection. Lifecycle budgets and request admission are application-owned source policies, not `.jig.toml` settings; there is no legacy-runtime switch. The `--metrics` and `--jobs` init options select generated source only; they are not persisted answers, and metrics export is enabled at runtime by the application's `METRICS_OTLP_ENDPOINT` setting. See [Rust applications on Batter](rust-applications.md) for ownership, operational limits, and migration guidance.

The `rust-react` preset renders a private root JavaScript workspace and pins Node plus the selected package manager. Fresh Yarn 4 scaffolds explicitly use the `node-modules` linker; adopted Yarn Classic and Berry PnP layouts remain project-owned and supported. Workspace membership is manager-specific: pnpm reads `pnpm-workspace.yaml`, npm and Bun read package.json workspaces, and Yarn additionally accepts its legacy object form. Unsupported or malformed authoritative workspace syntax fails closed instead of silently selecting another install boundary. For declared members, npm, pnpm, Bun, and Yarn Classic use the root project even when a nested lock exists; a nested modern Yarn Berry lock remains its own project. A standalone pnpm package beneath an unrelated parent workspace is installed with pnpm's explicit workspace opt-out. Contradictory metadata for an unused manager is ignored.

For node-modules installs, readiness covers the install tree of the root and every authoritative workspace member, including launcher contents and execution metadata; a member-local install or same-size shim replacement cannot hide behind a valid root tree. A missing, empty, or ignored-only real install root uses the same absent proof, so a root-hoisted install remains ready when ordinary tooling later creates only cache output in a previously absent member `node_modules`. Within each actual install root, only real top-level `.cache`, `.vite`, `.vite-temp`, and `.tmp` directories plus a regular `.DS_Store` are excluded as tool runtime output. The same names nested below a package, replaced with another filesystem type, or placed in a separately configured virtual store remain attested, as do unknown directories, package manifests, dependency metadata, symlinks, and executable launchers. Stamp v5 and marker v3/v2 remain compatible with receipts created while a member root was absent; a historical receipt created while an ignored-only container was already present safely requires one reattestation. A stale configured frontend is repaired by `scripts/jig bootstrap`, while a stale dev-only or discovered manager-owned directory reports its explicit per-directory checker bootstrap command. Dev never installs implicitly. On Linux, lock ownership includes the PID namespace as well as boot/start identity, and worker handoff stays bound to the exact captured process generation so PID reuse cannot authorize or spin a waiter.

The generated checker fingerprints every authoritative member manifest plus manager configuration and patch inputs. For Yarn, it also walks every in-repository ancestor between the selected app and its install scope, binding the nearest package-manager pin, Yarn configuration, and invoked runtime version into the receipt. Before any Yarn subprocess runs, intermediate authority paths plus configured `yarnPath`, plugin paths, and equivalent environment overrides must be literal, real in-repository paths; symlink-mediated, escaping, or unsupported dynamic forms fail closed. Its versioned receipt proves the installed structure: a node-modules receipt and deterministic structure digest, the complete effective Yarn PnP loader/data/cache companions, or an explicit empty-package proof when every effective manifest has no dependency sets. For Yarn Classic, the fingerprint includes the runtime's effective PnP/cache/path inputs, version, platform, and relevant environment overrides; after installation Jig stamps the exclusive artifact actually produced instead of reimplementing Yarn 1 flag precedence. Classic PnP proof binds local workspace manifests without hashing workspace source and recursively attests only referenced external-cache or unplugged package directories. Yarn Berry asks the pinned Yarn runtime for its effective linker and artifact paths, supports shared global and custom caches, and fingerprints only cache archives and unplugged directories referenced by the PnP runtime state plus the configured install state and required data/ESM loader. Unrelated shared-cache additions therefore leave readiness intact. Replacing, truncating, symlinking, or removing any authoritative input or required artifact invalidates readiness. Bootstrap, web CI, and browser E2E CI use the same checker and scope; generated workflows first provision a fallback Node so the Node-backed scope resolver can choose the exact version before cached setup. They synthesize the pinned fallback version file only when the resolver reports that no applicable file exists; malformed scope or authority errors keep their failing status. Local checks accept dependencies only when both proofs match. Before launch, `scripts/jig dev` applies workspace discovery and `--app` selection, then checks matching configured frontends, every Vite app, and discovered package-manager `run dev` apps with a package manifest in that resolved plan; unrelated direct env-port services do not become web dependency scopes. The preflight owns and bounds its checker process tree and removes Bash startup/function overrides that could spoof readiness. Historical managed checkers that do not advertise `dependencies-ready` retain their pre-preflight behavior until update, while a checker advertising that command must return its three-way readiness status or fail startup visibly. Install ownership is generation- and process-identity-aware: a dedicated worker keeps the lock while descendants run, including after its coordinator exits; a verified live coordinator remains authoritative for as long as its exact process generation is alive, so scheduler delay cannot expire a valid handoff. Kernel/UTC-stable start identities prevent live-owner theft, proved-stale locks can be recovered, and unresolved identities time out without destructive recovery. Linux identities combine the boot UUID with validated process start ticks. The generated pnpm workspace narrowly authorizes esbuild's pinned platform-binary install script; adding another `allowBuilds` entry authorizes dependency code execution and requires review.

The generated checker supports the stock macOS Bash 3.2 surface as well as newer Bash releases. Root and standalone structural proofs never expand an empty array under nounset. Yarn authority enumeration is captured synchronously so a producer error blocks readiness and receipt publication, and an install coordinator decides whether an interrupted `wait` still owns a live worker through Bash's job table rather than probing a reaped, recyclable PID. Generated web and browser-E2E workflows run every package script through `scripts/check-webapps.sh run-script <app-dir> <script>`; the separate pre-install validation step still reports missing required scripts before network work.

For npm, `npm-shrinkwrap.json` is the active lock whenever it exists and `package-lock.json` is the fallback; only the selected lock enters the readiness receipt, matching npm's precedence. Both names remain workflow/cache inputs so creating, removing, or switching authority schedules validation. Frozen and first-time npm installs explicitly select the complete root or standalone workspace scope, project location, real writes, lock creation, executable links, the current platform, and development, optional, and peer dependency classes. Hostile `NODE_ENV` plus inherited npm omit, dry-run, lock-only, global/prefix/location, platform, bin-link, or workspace-selection settings therefore cannot publish a partial or stale tree as ready. Managed package-script execution similarly pins the exact app, local project location, enabled current-workspace selection, required-script behavior, and complete dependency classes while removing ambient selectors that could redirect execution or synthesize `NODE_ENV=production`; an explicit application `NODE_ENV` remains intact. Use `scripts/check-webapps.sh run-script <app-dir> <script>` for that boundary. Registry/authentication, dependency layout, peer-resolution, and npm 12 install-script approval or denial remain project-owned; the downstream lint/build/test gates prove executable behavior. The dependency preflight additionally removes Bash directory, option, trace, and byte-exact exported-function controls as well as startup-file overrides before invoking the checker.

Fresh pnpm scaffolds set `enableGlobalVirtualStore: false` explicitly so local and CI pre-run validation use the same repository-local installed layout and never reconcile an environment-only default by rewriting executable shims. The checker binds that normalized setting into its pnpm runtime contract: global-store `true`, pnpm 11's unset value, and inherited npm/pnpm environment overrides fail before install; pnpm 10's legacy unset behavior normalizes to false. The structural proof excludes only regular files at the exact root paths `node_modules/.pnpm-workspace-state.json` and `node_modules/.pnpm-workspace-state-v1.json`, the volatile pnpm 10/11 validation caches. Creating, deleting, or rewriting those files therefore does not force a reinstall, but a symlink, directory, nested same-named entry, `.modules.yaml`, executable shim, package/link tree, or authoritative pnpm manifest, lock, configuration, hook, patch, or runtime change remains attested. pnpm's own pre-run dependency verification remains enabled.

The pnpm checker makes one bounded, hook-disabled configuration query and binds a normalized nonsecret layout contract—including linker, modules/virtual-store placement, hoisting, symlink/import behavior, cache and dependency-verification settings, and case-insensitive npm/pnpm environment overrides—alongside the exact pnpm version and platform. PnP, external artifact authority, unsupported custom layouts, and ambient overrides fail before installation. pnpm's receipt and workspace-state exclusions apply only at the actual scope root; the general tool-runtime cache exclusions above apply independently to each actual node-modules install root. Executable-shim content or mode and every remaining root/member package tree stay attested.

Each configured app directory is expected to support:

- install: `bun install --frozen-lockfile`
- lint: `bun run lint`
- typecheck: `bun run typecheck`
- build: `bun run build:bundle`
- test coverage: `bun run test:coverage`

Astro apps configured with `coverage_threshold = 0` explicitly disable coverage, and the checker prints that exemption. All other apps require a complete report, even at threshold zero; malformed percentages or thresholds fail the check. The coverage command must write `coverage/coverage-summary.json` in the app directory; generated local checks and web CI enforce each app's `coverage_threshold` from that summary. The generated SPA Vitest configuration includes production `src/**/*.{ts,tsx}` by default and excludes only tests, test setup, the render-only entrypoint, and generated UI primitives, so adding an untested feature or API module affects the advertised threshold instead of silently falling outside coverage.

## `dev` Shape

The `dev` table configures `scripts/jig dev` and `scripts/jig proxy`. This is runtime-owned local machine behavior, not an individually declared generated contract tool. Generated repos include a `[dev]` table with conservative defaults; repos that remove it use the defaults of the runtime selected for their contract epoch.

```toml
[dev]
proxy_port = 1355
https_port = 1443
https = false
http2 = true # HTTPS listener ALPN only; cleartext proxy traffic remains HTTP/1.1
lan = false
tld = "localhost"
workspace_discovery = false

[[dev.apps]]
name = "api"
kind = "env-port"
command = "cargo run --bin api"
port = 4000
proxy = true

[[dev.apps]]
name = "web"
dir = "apps/web"
kind = "vite"
argv = ["bun", "run", "dev"]
host = "127.0.0.1"
```

`proxy_port` is the TOML name for the HTTP listener and must be a stable nonzero port. The matching CLI override is `--http-port`; an explicit `--http-port 0` requests a kernel-assigned ephemeral port for that runtime, while generated service files still require a stable nonzero port. `https_port` is the HTTPS listener; the matching CLI override is `--https-port`.

The `[dev]` table accepts these keys. Unknown keys are rejected so typos do not silently change local runtime behavior.

| Key | Type | Default | Scope |
| --- | --- | --- | --- |
| `proxy_port` | integer TCP port | `1355` | HTTP proxy listener |
| `https_port` | integer TCP port or omitted | `1443` | HTTPS proxy listener when `https = true` |
| `https` | boolean | `false` | enable the HTTPS listener |
| `http2` | boolean | `true` | enable HTTP/2 ALPN on the HTTPS listener |
| `lan` | boolean | `false` | bind the proxy to `0.0.0.0` for trusted LAN testing |
| `tld` | string | `"localhost"` | private/local route suffix |
| `workspace_discovery` | boolean | `false` | discover JavaScript workspace apps |
| `apps` | array of `[[dev.apps]]` tables | `[]` | supervised app definitions |

CLI runtime flags override listener defaults for a single invocation: use `--https`/`--no-https`, `--lan`/`--no-lan`, and the diagnostic `--http2`/`--no-http2` pair when needed.

When a proxy already runs in the selected state directory, these flags are reuse requirements. Jig verifies its effective LAN binding and HTTPS HTTP/2 setting through a versioned capability response that requires the private health token and loopback client/host, then checks the response against the live health PID and current runtime generation. Either LAN mismatch and either HTTP/2 mismatch when HTTPS is requested fail before app spawn or route publication; an HTTP-only caller may reuse a proxy that also serves HTTPS. A proxy too old to report capabilities also fails closed. The error names requested and observed settings or unknown evidence plus the state directory. Use matching flags, or explicitly stop and restart the shared proxy with that state directory and the desired settings after accounting for other sessions; Jig never restarts it for you. The existing health PID response remains available to older clients.

App-specific HTTPS certificate preparation follows authenticated compatible proxy readiness and rechecks that readiness under the certificate lock before writing. Inconclusive health with any remaining runtime record blocks a new daemon and preserves the records and certificates, even when a different or ephemeral port was requested. Retry when the proxy stabilizes, or inspect and explicitly stop the proxy in that state directory before starting again. A temporary capability-probe failure asks for a retry during startup; while a development session is running, it counts toward the existing bounded proxy-health miss budget.

Each `[[dev.apps]]` table accepts `name`, `dir`, `kind`, `command`, `argv`, `port`, `host`, and `proxy`. Unknown app keys are rejected. `name` is required; `dir`, `command`, `argv`, `port`, and `host` are optional; `kind` defaults to `"env-port"`; `proxy` defaults to `true`. Both `[[dev.apps]].dir` and `[[frontend_apps]].dir` use repository-relative spelling with `/` separators (`.` is allowed); absolute, parent-traversing, and backslash-separated forms fail during config validation. Selected relative paths are then canonicalized and must remain inside the repository, so a symlink cannot bypass containment.

`tld` must use a private/local suffix: `localhost`, `local`, `test`, `internal`, or one subdomain beneath one of those suffixes such as `demo.test`. Public or browser-owned TLDs such as `dev`, `com`, and `io` are rejected so the proxy cannot mint routes that collide with routable DNS names.

Supported dev app kind values are `env-port` and `vite`.

`kind = "env-port"` starts the command with `PORT=<free-port>` and `HOST=127.0.0.1`, overriding inherited values so Jig controls apps that bind from those conventional variables. Framework-specific variables such as `VITE_PORT` or `SERVER_PORT` are not rewritten; configure those apps to honor `PORT`/`HOST`, fail on a busy port, or use a structured app kind that injects framework flags. `kind = "vite"` injects Vite-style `--port`, `--host`, and `--strictPort` flags when they are not already present. Jig also applies the same Vite flags to argv forms that directly invoke Vite, such as `vite`, `npx vite`, `bunx vite`, or `pnpm exec vite`. If a Vite argv already includes `-p` or `--port`, that value must match the Jig-assigned app port. For package-manager commands such as `bun run dev`, `pnpm run dev`, `npm run dev`, or `yarn run dev`, Jig inserts the `--` separator before Vite flags. The exact generated npm dev argv also neutralizes ambient npm package-routing, missing-script, and omit/include selectors while retaining explicit application environment and project npm policy; a custom npm argv continues inheriting all caller settings. Vite apps must use `argv`; shell-form `command` is rejected for Vite because safe flag injection requires structured arguments. If both `argv` and `command` are present, `argv` is used.

The Vite integration also sets Vite's `__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS` environment hook for the generated dev hostnames. Treat that hook as a Vite compatibility boundary: if your Vite version changes or removes it, use explicit Vite `server.allowedHosts` config or `kind = "env-port"` until Jig is updated.

Generated repos may contain both legacy `[[frontend_apps]]` and matching `[[dev.apps]]` entries. In that shape, `[[frontend_apps]]` keeps CI and coverage metadata, while `[[dev.apps]]` owns local `scripts/jig dev` settings and takes precedence. Every frontend app must have a same-name dev app with the same `dir`; extra dev-only apps are allowed. Legacy `[[frontend_apps]]` entries are still supported as a fallback only when no `dev.apps` are configured, so older generated repos can use the proxy.

To migrate a legacy frontend entry, create a matching `[[dev.apps]]` entry with the same `name` and `dir`, set `kind = "vite"` for Vite-style frontends, and set `argv` to the package-manager dev command such as `["bun", "run", "dev"]`. `coverage_threshold` stays with the older frontend check workflow and is not used by `scripts/jig dev`; keep any build, lint, typecheck, or coverage commands in project-owned scripts or Make targets.

Jig rejects unknown top-level `.jig.toml` keys and unknown keys inside known tables. During upgrades, remove experimental keys or move repo-local notes outside `.jig.toml`; template-owned compatibility keys are listed in the required and optional sections above.

When `workspace_discovery = true`, Jig discovers common JavaScript workspace package globs under the repo root after `JIG_DEV_ALLOW_WORKSPACE_DISCOVERY=1` is present in the environment, because discovered package `dev` scripts are executable repo code. The matching one-shot CLI override is `scripts/jig dev --discover-workspace`. Discovery supports `*`, `**`, and leading `!` exclusions, but not brace expansion such as `apps/{web,admin}`. Discovery skips `node_modules`, dot-directories, symlinked package directories, and canonical paths outside the repo root. Glob expansion fails closed after 10,000 matches; narrow workspace globs in very large monorepos.

`scripts/jig dev` only launches configured `[[dev.apps]]`, legacy `[[frontend_apps]]`, or workspace-discovered apps. It does not run the generic top-level `dev_command`; keep repo-wide commands that do not bind a supervised app port in project-owned scripts or Make targets. When `--app` is present, Jig validates the complete semantic configuration first, applies the name selection, and only then resolves selected app directories. A stale or missing unselected directory therefore cannot block a valid explicit selection, while an invalid name, kind, command, host, proxy setting, or legacy/dev relationship still fails globally; without `--app`, every configured directory remains required.

Each dev app defaults to `host = "127.0.0.1"` and `proxy = true` unless a `[[dev.apps]]` entry overrides them. This is the backend target host that Jig forwards to, not the proxy listener address. Proxied dev apps, including legacy `[[frontend_apps]]` entries, must target loopback IP literals such as `127.0.0.1` or `::1`; use `scripts/jig proxy alias` for deliberate proxied non-loopback local tunnels. A `proxy = false` app is launched directly without publishing any Jig proxy route, so its `host` value is only passed to the child process as the app bind target. Set `port` only when an app must use a fixed backend port; otherwise Jig assigns a free port in the local app range.

On Unix, foreground `dev` and `proxy run` sessions distinguish SIGINT, SIGHUP, and SIGTERM, clean every owned child/process group and route, report the signal in human and JSON output, and exit with 130, 129, or 143 respectively. These cancellations are structured stopped states rather than generic runtime failures. Startup route, certificate, runtime, proxy-start, and readiness waits observe the same termination intent; interruption during route publication cleans the ready-but-unpublished child and does not leave a route. The first signal requests graceful cleanup; any later signal escalates to prompt forced process-tree cleanup while preserving the first signal's reported reason and exit status. Once an app process can exist, the handler publishes only atomic intent and child termination plus route mutation stay on the ordinary foreground thread; before any owned resource exists, a later signal may use the platform's conventional immediate-exit path. Foreground termination registration is process-one-shot: callbacks remain generation-scoped and retirement is fail-closed, but another foreground dev/proxy command in the same host process is rejected with guidance to start a new Jig process. This avoids reusing mutable signal state while a callback selected under an earlier operating-system registration might still enter. On Linux, every unreadable or malformed `/proc/<pid>/stat` entry is checked with `getpgid`; it is skipped only when that proves a different group or a vanished process. One absolute cleanup deadline is checked throughout procfs enumeration, stat reads, and fallback membership probes; expiry is an error rather than evidence that the group is empty. Owned or unclassifiable entries remain fail-closed, and an uncertain or empty SIGTERM-phase scan escalates to SIGKILL before two post-kill empty scans may prove the group is gone. On macOS, non-consuming child observation treats stop, trap, and continue records as running; group `EPERM` is accepted only after a fresh terminal observation and an atomic two-slot membership snapshot prove the exact unreaped leader is the sole remaining member. Additional members—including transient zombies—stay pending under the fixed cleanup deadline, so an unsignalable live member still fails closed. Unix targets without a process-group membership scanner retain a bounded SIGTERM grace period before forcing the group; a later signal bypasses the remainder.

TERM grace and SIGKILL confirmation each receive one absolute process-cleanup phase deadline. Direct-leader exit and transitions between running/exited helpers do not replenish that budget; procfs opening, iterator advances, stat/fallback classification, final live/empty acceptance, and polling sleeps all remain bounded by the same phase value. TERM exhaustion begins a new forced-cleanup phase rather than reusing an exhausted deadline.

Cleanup is armed before any proxy startup child can spawn. Published process routes carry the exact owner PID/start token, and every success or maybe-committed error path removes only that owned route; an older session cannot delete a newer replacement. The first supported signal remains graceful while owned finalization is active, and only a later signal forces that cleanup. After every resource owner has finished, Jig retires the resource/generation state before restoring handlers; a signal entering after that cutover takes the platform's conventional immediate-exit path instead of being cleared by teardown. Targets without safe process-tree supervision reject app launch before spawning.

When running multiple apps with `scripts/jig dev`, Jig treats them as a tied dev session: when the first child process exits, Jig removes the session routes and terminates the remaining child processes.

On Linux and macOS, CLI `dev` launches keep the owning supervisor in a separate Unix session connected to the invoking CLI by a private lifetime socket. If the invoking CLI exits abruptly or its process group is killed, the worker observes socket closure and performs the same bounded preflight, app-tree, and route cleanup as SIGTERM. Normal terminal signals are forwarded to the worker, and the CLI preserves its output and exit status. The supervisor PID reported by `dev status` is the worker PID, not the invoking CLI PID. This protection applies to new CLI `dev` launches, including `--no-proxy`; direct library calls and `proxy run` retain their existing supervision. Killing the owning worker itself with SIGKILL, or killing both processes, can still leave an orphan. Existing sessions are not retrofitted by upgrading the executable.

For an orphan with a live app, `dev stop` and `dev --replace` report the surviving app PID and recovery guidance. Inspect `scripts/jig dev status --json`, independently verify and stop the remaining app processes, then retry `scripts/jig dev stop` or `scripts/jig dev --replace`. The stop-only `--forget-ambiguous-orphans` option cannot bypass live or uncertain process identities. A successfully retired orphan does not guarantee that replacement apps will start: an app's own initialization failure is reported separately, with the completed recovery retained in the report.

The proxy state directory also holds a private registry for active tied dev sessions. Records are keyed to the canonical repository root and carry supervisor/app observations, durable pre-spawn state, a durable preflight-cleanup obligation, an explicit cleanup-required marker, and an authenticated loopback control endpoint; `scripts/jig dev status` and `scripts/jig dev stop` expose only sanitized session data, never the control credential. Bare status is read-only and limited to the current repository. Bare stop targets all registered sessions for that repository, succeeds when none exist, and asks the live supervisor to use its retained child handles for cleanup. If the supervisor is gone while preflight cleanup is unconfirmed, an app spawn is pending or unknown, or a registered identity remains live or cannot be classified safely, Jig returns `ok: false` and retains the record without signaling persisted numeric PIDs. If cleanup evidence is complete and every exact registered identity is absent, status labels the session `recoverable`; ordinary same-repository `dev` launch, explicit `dev stop`, or `dev --replace` may then retire an overlapping dead orphan, removes only process routes still owned by its recorded PID/start-token pairs under the shared state lock, and emits a structured recovery notice that preserves app targets, spawn states, last-known PIDs, and explicitly forgotten ambiguities for diagnosis. Successful recoveries are separate from blocking warnings, and foreground `dev --replace` results retain recoveries completed before the replacement session was claimed. After independently confirming that no unrecorded process from interrupted preflight or spawn work remains, `scripts/jig dev stop --forget-ambiguous-orphans` may forget only dead-supervisor records blocked by unconfirmed preflight cleanup or pending or untracked spawn evidence. It still refuses any live or uncertain registered process identity, never signals a stored PID, and records that process absence could not be proved.

Bare `scripts/jig dev` automatically retires eligible dead overlapping claims from the same canonical repository without signaling persisted PIDs, preserving unrelated sessions and routes and reporting recovery even if later startup fails. `scripts/jig dev --replace` additionally resolves live conflicts by requesting authenticated shutdown of overlapping registered sessions from that repository, then atomically retrying the claim. It refuses cross-repository ownership, unregistered live process routes, and newly observed concurrent claims. This means a process launched by a pre-registry Jig version or by an ad-hoc command is never killed merely because its route hostname conflicts; stop that process explicitly and run `scripts/jig proxy prune` once.

When the original repository no longer exists, use `jig dev status --all --state-dir <path>` or `jig dev status --session ID --state-dir <path>` from any directory. These selectors read saved identities without opening the old repository, including no-proxy and legacy migration blockers. `jig dev recover --session ID --state-dir <path>` retires eligible metadata and exact-owned routes without stopping a process; `jig dev stop --session ID --state-dir <path>` can instead request authenticated shutdown of that exact live session. The stop-only ambiguity override remains explicit. A missing exact ID is a successful no-op, and no selector expands a prefix or wildcard.

Session lookup uses the same proxy state-directory resolution as launch. With the default, no extra flag is needed; with an isolated state directory, use `scripts/jig dev --state-dir <path>` for launch, `scripts/jig dev status --state-dir <path>`, and `scripts/jig dev stop --state-dir <path>`. The status and stop subcommands do not accept launch-only app, discovery, replacement, or listener flags. `--forget-ambiguous-orphans` is a stop-only repair option and is never implied by `--replace`.

Jig chooses automatic app ports with a local bind probe against every socket address resolved from each app's configured target host, then starts the child command and waits for the target port before publishing the process route. Readiness has no fixed wall-clock timeout because first-time compilation can legitimately take several minutes; the wait ends when the app listens, exits, or the user interrupts the session. The probe does not reserve the socket across arbitrary package scripts, so Jig verifies that the observed listener belongs to the spawned child process group before publishing. If a concurrent local process steals the port or the app rebinds to a different port, Jig reports an app readiness failure instead of publishing the bad route.

App stdout and stderr are collapsed during a dev session. On an interactive terminal, Jig replaces the raw stream with one animated, colored status line per starting app, using the latest meaningful child-process message (for example, `[..] api · Compiling example-app`). The line follows the actual stderr terminal width and clips Unicode by display width. It is cleared when the app becomes ready, leaving only the compact app table. If an app fails during startup or exits unsuccessfully, Jig stops its process group and then prints that app's captured output tail (up to 2 MiB) before the failure summary. Successful app output, interrupted output, and output from apps stopped only because another app failed remain hidden. `NO_COLOR` disables color while preserving the live status line.

`scripts/jig proxy run` uses `--` before the command to run, for example `scripts/jig proxy run web -- vite --open`. Use `scripts/jig proxy run web --no-proxy -- <command>` when you only want Jig to assign `PORT`/`HOST` and supervise the process without registering a proxy route. App execution options such as `--kind` and `--port` still affect that direct child process; proxy listener options such as `--http-port`, `--https-port`, `--https`, `--lan`, and `--tld` are rejected with `--no-proxy`.

`scripts/jig dev` and `scripts/jig proxy run` execute repository-configured commands and package scripts. Only run them in repositories you trust.
`[[dev.apps]]` commands and `proxy run -- <command>` are executed from the configured app directory with Jig-provided `PORT` and `HOST` values, and they inherit the invoking shell environment so ordinary dev credentials and toolchain variables keep working. The reserved `JIG_VAULT_PASSPHRASE` and `JIG_VAULT_NEW_PASSPHRASE` variables are the exception: every non-vault Jig command withholds them at startup (see [Vault Runtime](#vault-runtime)). Derived `JIG_DEV_<APP>_{HOST,PORT,ORIGIN,URL}` values are runtime-owned coordinates for the current selection: inherited copies are removed before Jig injects the selected apps, preventing an omitted or stale service from impersonating current topology. Unrelated controls such as `JIG_DEV_BIN` and `JIG_DEV_ALLOW_WORKSPACE_DISCOVERY`, generic project variables such as `API_ORIGIN`, and the rest of the caller environment remain inherited. Generated SPA/admin Vite configs prefer the current `JIG_DEV_API_ORIGIN`, then a nonblank `API_ORIGIN`, then their stable proxy hostname; use `API_ORIGIN=... scripts/jig dev --app web` when the backend is managed separately. The generated Playwright server sets both origin variables to its isolated backend. The string `command` form runs through the platform shell from committed repo configuration; use it only for trusted repos and prefer `argv` for literal argument passing. The long-running background proxy is different: Jig launches it with a cleared environment plus explicit proxy state and minimal toolchain variables, and Unix background starts detach from the caller's working directory. Apps that prefer framework-specific port variables must be configured to derive them from `PORT` or use a Jig app kind that supplies equivalent flags.

Equivalent portable config spellings such as `web`, `./web`, and repeated separators use one lexical identity for frontend/dev relationships; absolute, parent-relative, case-only, and symlink-alias spellings do not become portable aliases. Selected app paths remain canonical through containment and readiness checks.

The proxy process is shared local runtime state and can outlive a `scripts/jig dev` session. Use `scripts/jig dev stop` to stop this repository's registered app sessions; use `scripts/jig proxy stop` when you want to shut down the shared background proxy listener itself. Proxy and dev-management commands print their JSON response before returning when `--json` is supplied; when a response contains `ok: false`, including stop refusals that deliberately retain runtime files to avoid terminating an unrelated process, the CLI exits nonzero so scripts should inspect its `warning` or `warnings` field. Successful orphan retirement is reported separately in the `recoveries` array.

The proxy is intended for trusted local development and trusted LAN testing only; it does not provide authentication or multi-tenant isolation.

Routes and aliases are repo-scoped by default. For example, in a repository named `demo`, `scripts/jig proxy alias api --port 8080` registers `api.demo.localhost`, matching the same certificate wildcard used by `scripts/jig dev` apps.

Aliases default to `127.0.0.1`. If you pass `--host`, it must be an IP literal; DNS names are rejected so alias routing cannot depend on mutable hostname resolution. Non-loopback alias targets require `--accept-non-loopback-target`; treat those aliases as local access grants to that target IP and avoid pointing them at sensitive internal services. In LAN mode, aliases may only target loopback IP literals so `0.0.0.0` proxy binding cannot expose arbitrary internal hosts.

Forwarded HTTP and WebSocket requests use the routed development hostname in `Host` and `x-forwarded-host`. Jig replaces inbound `x-forwarded-for` with the direct client address instead of trusting client-supplied chains. Apps that enforce hostnames should allow the generated route names.

Proxy forwarding appends a standard `Via` hop marker to HTTP and WebSocket requests and responses, using the inbound protocol version such as `1.1 jig` or `2.0 jig`. HTTP request bodies are streamed with a 100 MiB forwarding limit, so large upload workflows should bypass the proxy or raise that limit in code. Backend HTTP requests are normalized to HTTP/1.1 even when the client reaches the TLS listener over HTTP/2; HTTP/1 keep-alive is disabled so each HTTP/1 client request uses a fresh connection. The health endpoint requires a loopback client address, a loopback `Host` value, and the per-run health token stored in the private proxy state directory. When the connection limit is reached, the proxy applies backpressure before accepting more sockets, so clients may wait in the OS backlog or time out; slow TLS handshakes are bounded by a short handshake timeout. HTTP/2 is additionally bounded by the configured max concurrent streams per connection and a global active-request limit.

Non-upgrade WebSocket backend responses are drained with a bounded 10 MiB body limit so error pages can be returned without allowing unbounded buffering.

The proxy stores mutable local state under `~/.jig/proxy` by default, or `JIG_PROXY_STATE_DIR` when set. Commands that accept proxy runtime flags also accept `--state-dir <path>` for explicit per-call isolation. This state is deliberately outside `.agent/state` because routes, PID files, port files, certificates, and advisory lock files are mutable machine-local runtime data. Route state is versioned JSON. Route hostnames are shared state-dir keys: if multiple repos use the same state directory and hostname, Jig treats that as the same route and refuses live process-route replacement. Shared state directories reuse one leaf certificate and add hostnames for live routes and aliases, so use separate state directories when many repos or aliases would otherwise make the certificate SAN list too large. State mutations use advisory locks and wait up to 30 seconds before reporting a lock timeout. On Unix, Jig makes the newly created default state parent (`~/.jig`) and the default, newly created, or empty explicit state directory mode `700`; existing default parents and existing non-empty explicit state directories must already be mode `700`.

A proxy 404 uses the Jig landing-site visual style and links to routes in the active state directory to help local loopback debugging. Other Jig-generated proxy errors use the same error-page shell. Non-loopback clients receive a hidden route list. Use separate `JIG_PROXY_STATE_DIR` values when you do not want unrelated repos to share route listings.

Route and certificate caches include file-content signatures plus a short freshness window. Normal route and certificate writes are picked up immediately; a stale read should last no longer than about 500 ms. Dead process routes are filtered from live reads; run `scripts/jig proxy prune` when you want that cleanup persisted to the route file immediately.

`lan = true` binds the proxy to the IPv4 wildcard address `0.0.0.0` and reports the detected LAN IP address when one is available. The detected IPv4 LAN address is captured when the proxy starts and is also used by the proxy self-loop guard, so restart the proxy after changing networks before relying on the new address. Other devices still need a DNS or hosts-file entry for repo-scoped names such as `web.demo.localhost`, or they must send that hostname as the HTTP `Host` header.
LAN IP detection connects an unbound UDP socket to `8.8.8.8:80` to select the outbound interface without sending application data to that address.

On the local machine, the default `.localhost` names resolve to loopback automatically. If you configure `tld = "test"`, `tld = "local"`, or `tld = "internal"`, add hosts-file, DNS, or mDNS resolution for the generated repo-scoped names before expecting browsers to resolve them. Certificates are generated for Jig route hostnames and explicitly configured additional DNS names; custom multi-label TLDs do not imply that the bare TLD itself is covered. Wildcard additional DNS names such as `*.demo.localhost` add the stripped subtree (`demo.localhost`) to the local CA name constraints, so keep them repo-scoped rather than broad.

Generated leaf certificate PEM files contain the leaf certificate. Trust-aware clients should import the Jig local CA through `scripts/jig proxy cert trust --accept-trust-scope` or configure their trust store with the generated CA certificate.

LAN mode exposes the Jig proxy, not the child app process directly. Jig still starts child apps on loopback IP literals (`HOST=127.0.0.1` or Vite `--host 127.0.0.1`) and routes LAN traffic through the proxy. Health and administrative endpoints remain loopback-only. When HTTPS and LAN mode are both enabled, Jig includes the detected IPv4 LAN address in the generated certificate names when one is available; switching networks can change that IP, so regenerate the leaf certificate if browsers report a name mismatch after moving networks. For `tld = "local"` in LAN mode, Jig does not add broad `local` or `*.local` certificate names; use repo-scoped route hostnames or explicit additional DNS names instead.

In LAN mode, Jig-owned process routes remain reachable because Jig starts and supervises their child apps on loopback IP literals. Alias routes remain loopback-client-only; local loopback clients can still use those aliases for remote tunnels or shared development services.


If a proxy is already running without HTTPS and a later command asks for HTTPS, stop and restart the proxy with HTTPS using the same `JIG_PROXY_STATE_DIR`. Use separate state directories for worktrees that need different HTTP/HTTPS listener settings.

Ports below `1024`, including `80` and `443`, usually require elevated bind privileges on Unix-like systems. Jig attempts the bind and reports the OS error with an actionable hint when it fails. On Linux, grant the installed Jig binary `cap_net_bind_service`; on macOS, use a root-owned LaunchDaemon or forward 80/443 to unprivileged Jig proxy ports.

Useful commands:

- `scripts/jig dev`
- `scripts/jig dev --app web`
- `scripts/jig dev status`
- `scripts/jig dev --replace`
- `scripts/jig dev stop`
- `scripts/jig proxy start`
- `scripts/jig proxy stop`
- `scripts/jig proxy list`
- `scripts/jig proxy prune`
- `scripts/jig proxy run web -- vite`
- `scripts/jig proxy alias api --port 8080`
- `scripts/jig proxy cert generate`
- `scripts/jig proxy cert status`
- `scripts/jig proxy cert trust --accept-trust-scope`
- `scripts/jig proxy cert untrust --accept-trust-scope`
- `scripts/jig proxy service install --accept-service-scope`
- `scripts/jig proxy service status`
- `scripts/jig proxy service uninstall`

`scripts/jig proxy service install --accept-service-scope` writes the user service file and attempts to load/start it with the platform service manager after you acknowledge that scope. Jig invokes the service manager from fixed system tool locations rather than the invoking shell's `PATH`. It refuses to overwrite an existing service file with different contents; uninstall or remove that file before installing a changed definition. `scripts/jig proxy service uninstall` attempts to stop/unload it before removing the file and keeps the file in place when unloading fails.

Service installation records the canonical path of the currently running `jig` executable. Verify the launcher path before installing or reinstalling the service, especially after replacing a local development binary.

`scripts/jig proxy cert trust --accept-trust-scope` installs a local CA through the platform trust tooling after acknowledging the trust scope. On macOS Jig targets the login keychain. On Linux Jig uses p11-kit `trust anchor` when available and then refreshes CA bundles with the distribution command it finds in fixed system tool directories; depending on distribution policy, those Linux steps may use a user trust store or require privileges. The CA is name-constrained to configured Jig development DNS names plus loopback and detected IPv4 LAN addresses, but `ca-key.pem` is still sensitive local TLS material. Keep it private, exclude the proxy state directory from backup or sync tools that may copy private keys outside local filesystem permissions, use a dedicated `JIG_PROXY_STATE_DIR` when isolation matters, and do not trust the CA unless HTTPS proxying needs browser trust.

`scripts/jig proxy cert untrust --accept-trust-scope` removes matching Jig Dev Proxy Local CA certificates by fingerprint where the platform tooling can manage them after you acknowledge platform trust-store mutation. On macOS this deletes matching certificates from the login keychain rather than only toggling trust settings; manually remove copies installed in other keychains, and run the command again if it reports that more matching certificates may remain. On Linux, Jig removes the current CA's exact p11-kit trust anchor when `trust list --filter=ca-anchors` reports it and refreshes the system CA bundle with `update-ca-trust extract` or `update-ca-certificates` when one is available; distribution policy determines whether those steps need privileges.

If the local CA key may be compromised, run `scripts/jig proxy cert untrust --accept-trust-scope` before `scripts/jig proxy cert generate --force`, then trust the regenerated CA only if needed. On macOS, `generate --force` refuses to replace a currently trusted Jig CA by fingerprint so an old trusted root is not orphaned. On Linux, Jig also checks p11-kit's trusted CA anchor list for a Jig Dev Proxy CA label when `trust` is available. On other platforms, Jig records successful Jig-managed trust operations in the state directory and refuses forced replacement while that marker still matches the current CA.

## Vault Runtime

Quick start:

```sh
scripts/jig vault init
scripts/jig vault migrate --to 3
scripts/jig vault field set jig://Production/RESTIC_PASSWORD --value-prompt
printf '%s' 'local' | scripts/jig vault field set jig://Production/MODE --text --value-stdin
scripts/jig vault exec --env-file .env.jig -- command
scripts/jig vault audit verify
```

`jig init` and `jig adopt --write` initialize a repo-scoped local vault by default. Pass `--no-vault` to skip that local setup. `jig adopt` without `--write` remains a side-effect-free preview and does not create vault state.

At a glance:

- Terminal commands prompt for the vault passphrase; guided `jig init` asks its project-shape questions first. Without a terminal, commands use an operator-provided `JIG_VAULT_PASSPHRASE`, and init errors point to `--no-vault` when local vault setup should be skipped. Passphrase entry is always an operator step; agents never request, choose, or set the passphrase.
- `jig init --no-input` and `jig adopt --write --no-input` never prompt for the vault passphrase; pass `--no-vault`, or have the operator provide `JIG_VAULT_PASSPHRASE` through automation outside any agent session.
- Only `vault` commands, and `jig init` or `jig adopt --write` when they set up the vault, read `JIG_VAULT_PASSPHRASE` and `JIG_VAULT_NEW_PASSPHRASE`. Every other command removes both at startup, so checks, `jig run` actions, `scripts/jig dev` apps, `proxy run` commands, loop and Codex workers, agent launches, and doctor probes never inherit them.
- `--defaults` is also treated as automation intent for vault setup: when vault setup is enabled and no passphrase environment variable is present, Jig captures the new vault passphrase before rendering so it can initialize the vault after repo files are written.
- Generated repos default to a repo scope declared in `[vault]`; `--global` is an explicit logical escape hatch and is rejected unless `[vault].allow_global = true`.
- `--home` is an explicit physical vault-home override for diagnostics and tests; it bypasses repo scoping and `[vault].allow_global`.
- Canonical references are `jig://ITEM/FIELD`; the selected vault supplies the project context.
- Concealed and text fields are both encrypted. `vault exec` redacts only concealed fields; the compatible `vault run` broker redacts every injected value of at least 4 bytes, text fields included.
- `vault tui` is the keyboard-first management plane for one fixed scope; it shows non-secret text in ordinary frames while keeping concealed values hidden and auto-locks after five minutes without terminal input.
- `vault read` and `vault inject` are controlled exact-byte reveal paths and never produce JSON values.
- `vault exec` is a transparent streaming developer wrapper; the compatible `vault run` remains a constrained, buffered broker.
- `vault secret` remains compatible vocabulary for concealed fields.
- `vault run --env` and `--file` mappings accept a legacy secret name or a canonical `jig://ITEM/FIELD` reference.
- On Unix, `vault run --file VAR=SOURCE` writes a secret to a private `0600` temporary file and passes the path through `VAR`; non-Unix platforms reject `--file`.
- `vault run` returns redacted JSON and mirrors the child process exit status, but output is buffered before display.
- Vault reduces accidental secret exposure; it is not a child-process sandbox.

`scripts/jig vault ...` manages machine-local encrypted secret state. Vault state is runtime-owned and deliberately lives outside `.agent/state`. Generated repos store non-secret scope metadata in `.jig.toml`:

```toml
[vault]
scope = "repo"
scope_id = "01J..."
allow_global = false
```

When a command runs inside a repo with `scope = "repo"`, Jig resolves fields under `~/.jig/vault/scopes/` by default. The physical scope directory is derived from the canonical local repo root plus the non-secret `scope_id`, rather than from `scope_id` alone, so copying `.jig.toml` to another repo cannot select the first repo's vault namespace. Moving or renaming a repo changes that trusted local namespace, for its linked worktrees too; encrypted backup and absent-home restore are the supported way to move the vault intentionally. If `JIG_VAULT_HOME` is set, it is treated as the local vault base for repo scopes, so the scoped home is below `$JIG_VAULT_HOME/scopes/`. Repos without `[vault]` keep legacy user-level behavior and resolve the physical vault home directly from `--home`, `JIG_VAULT_HOME`, or `~/.jig/vault`. Relative `--home` and `JIG_VAULT_HOME` values are supported and resolve from Jig's process working directory; a generated `scripts/jig` launcher runs Jig from its owning repository root, while a direct `jig` invocation uses the caller's current directory. Leading parent traversal such as `../recovery-vault` remains valid when its prefix exists, but restore rejects `..` reached only after a missing component—such as `missing/../recovery-vault`—before creating anything, matching operating-system pathname resolution rather than silently rewriting the path. Re-adopting a legacy repo adds a new repo scope and reports that migration in the command notes; existing global-vault fields are not copied automatically. The `--home` flag is an explicit physical-home override for diagnostics, recovery, and tests and bypasses repo scoping plus `[vault].allow_global`; use it only when you intentionally want a specific vault directory. The `--global` flag selects the user-level global vault, but scoped repos reject it unless `[vault].allow_global = true`.

A linked Git worktree (`git worktree add`, including Codex and Jig loop task worktrees) shares its main checkout's repo-scoped namespace. Jig hashes the corresponding path in the main checkout with the unchanged recipe, keeping a nested `.jig.toml` at the same relative location, so the worktree and the main checkout read and write the same vault. Jig proves the link only from on-disk Git metadata; it ignores `GIT_*` environment variables, config includes, and `git` output. The worktree's `.git` must be a regular pointer file owned by the current user. The administrative directory it names must sit directly in the common Git directory's `worktrees/`, its `commondir` must resolve to that same common directory, and its `gitdir` back-link must name this worktree's `.git`. Only a writer of a repository's own `.git` can therefore join that repository's namespace. The corresponding path is never resolved through symlinks, so a symlink in the main checkout cannot select another repository's namespace, and a path inside an independent repository nested in the main checkout keeps the worktree's own namespace. Submodules, separate-git-dir and bare repositories, and common directories whose `config` or `config.worktree` sets `core.bare` or `core.worktree` also keep checkout scoping; that config check is a best-effort scan. Existing data wins: when the checkout's own namespace already holds a vault, as earlier Jig versions created for each linked worktree, Jig keeps resolving that vault instead of sharing, so an upgrade never strands persisted secrets. Structured vault responses then report `vault_worktree_local: true` and value-free operator migration steps in `vault_worktree_local_guidance`: rename the worktree vault directory to exactly the shared path (after removing an empty shared directory), or copy the fields it still needs into the shared vault from the main checkout and move it aside. Sharing starts once the worktree's own namespace no longer holds `vault.json`. Without such a vault, a checkout whose `.git` claims to be a linked worktree but fails the proof, such as a worktree moved without `git worktree repair`, fails closed with repair guidance instead of falling back to an empty namespace; with one, it keeps that vault and its guidance names the repair. A failure to inspect the shared vault home or the checkout's Git metadata never blocks a kept vault. Structured vault responses report the shared repository root as `vault_main_checkout_root`, and `info` and doctor show it and the worktree-local flag. Sharing across worktrees requires an absolute `JIG_VAULT_HOME`, because a relative base resolves from each worktree's own launcher directory. Loop and Codex task workers in linked worktrees now resolve the main checkout's vault, but they still cannot unlock it non-interactively: Jig withholds the reserved passphrase variables from every non-vault command and its children (see [Passphrase withholding](#passphrase-withholding)).

Worktree sharing changes which namespace a linked worktree without its own vault resolves. Earlier Jig versions gave each linked worktree its own namespace, hashed from the worktree's own path, so a fresh worktree now sees the main checkout's vault instead of an empty one. A worktree that already holds such a vault keeps it, and `info` and doctor flag it as worktree-local, so no coordinated migration is required. Runtimes from before and after this change can still disagree in a worktree without its own vault: an earlier runtime selects the worktree's own empty namespace, and a vault it creates there becomes a kept worktree-local vault for the newer runtime. Run vault setup from the main checkout.

Outside any Jig repository, with no `.jig.toml` in the current directory or its parents and no valid `JIG_REPO_ROOT`, a direct `jig vault` invocation uses the legacy user-level vault. When a discovered `.jig.toml` or its contract fails to load, repo and `--global` selection fail closed with the load error and value-free guidance instead of falling back to the user-level vault: fix the reported problem or ask the operator rather than deleting or bypassing the configuration. Placeholder harness files created only to reach the vault are unsupported. For direct invocations, only `--home` skips repository configuration; the generated `scripts/jig` launcher always validates the repository first, even with `--home`. An invalid `JIG_REPO_ROOT` override is ignored with a warning and discovery proceeds, as for other contextless commands.

### References, fields, and format compatibility

Every canonical reference has exactly two project-local segments: `jig://ITEM/FIELD`. Each segment is an ASCII identifier containing letters, digits, `_`, `-`, or `.`, subject to the CLI length limits. A reference never names a repository and never changes the selected scope. For example, `jig://Production/RESTIC_PASSWORD` means `Production/RESTIC_PASSWORD` in the vault chosen by the current repo, `--global`, or `--home`; `jig://Project/Production/RESTIC_PASSWORD` is invalid.

Versions 2 and 3 store a handling kind with every field. `concealed` is the default and contributes its raw and supported encoded forms to output redaction. `text`, selected with `field set --text`, is still encrypted with the same vault state but is not treated as a masking needle by `vault exec`. Use text for contextual values that may legitimately appear in output; the distinction never means plaintext-at-rest. The compatible `vault run` broker is the exception: it redacts every injected value of at least 4 bytes regardless of kind, so prefer `vault exec` when a text value should stay visible.

`vault run --env` and `--file` mappings accept canonical references as well as legacy secret names. `jig://ITEM/FIELD` resolves the same field as the legacy `ITEM/FIELD` name in every vault version, and audit details record that same `ITEM/FIELD` key. Mappings are validated before passphrase capture. A missing canonical reference is reported in its `jig://ITEM/FIELD` spelling.

| Vault or command | Current Jig behavior | Compatibility consequence |
| --- | --- | --- |
| Version 1 vault | Reads, lists, audits, reveals, injects, runs, and executes; every value is treated as concealed | Run `vault migrate --to 3` (or `--to 2`) before field mutation, import, passphrase rotation, or backup |
| Version 2 vault | Supports concealed/text fields and all lifecycle operations; existing version 2 vaults are never migrated implicitly | Older Jig rejects version 2 rather than silently discarding field kinds; `vault migrate --to 3` upgrades explicitly |
| Version 3 vault | Created by `vault init`; adds an independent audit root plus an encrypted, header-authenticated state generation anchored to its mutation audit event | Version 2 readers reject version 3 vaults and backups instead of misreading them |
| `vault secret` on version 2 or 3 | Compatible API and CLI vocabulary over concealed fields | Existing scripts can migrate independently of field-oriented callers |
| `vault run` | Retains the constrained cleaned-environment broker; mappings accept legacy names or `jig://ITEM/FIELD` references | Broker semantics do not change, but a nested non-interactive `vault run` under a Jig check, action, dev app, or Jig-launched agent no longer inherits an exported passphrase (see [passphrase withholding](#passphrase-withholding)); older Jig rejects `jig://` mappings |
| `vault exec` | Transparent inherited-environment, inherited-stdin, streaming execution | Use it for ordinary developer commands and, under the [coding agent](#coding-agents) rules, an agent's task command; use `run` when its constraints are required |

Migration is explicit, one-way, and atomic. Supported transitions are 1->2, 1->3, and 2->3; requesting the vault's current version only verifies it and changes nothing. Downgrades and unknown targets are refused before any write. Migration keeps the vault ID, values, field kinds, timestamps, and audit history; a version 3 migration seeds its audit root with the existing audit key so every historical audit record still verifies. There is no downgrade command. After a vault ID has been witnessed as format 3 on this profile, restoring its pre-migration format 2 backup with the current runtime also produces format 3 and fences the other copies on this profile. Choosing a different target home does not regain older-reader compatibility; see [rollback witness and recovery](#rollback-witness-and-recovery) before restoring.

If automatic vault initialization fails after `jig init` or `jig adopt --write` has rendered repo files, Jig leaves the repo files in place and reports the vault error with a recovery command. Fix the reported vault or config issue, then run `jig vault init` from the repo root.

Jig creates or tightens vault directories to owner-only permissions, so do not point `JIG_VAULT_HOME` at a shared directory. Because macOS access control lists apply independently of mode bits, Jig also clears every ACL entry, including inherited ones, from the vault home before creating state files in it and from `vault.json`, `audit.jsonl`, and `vault.lock` before writing them, so existing state files lose such entries the next time Jig writes them. It refuses to create or use a vault home whose nearest existing containing directory has an ACL that lets another user add or remove its entries, delete or rename it, or change its permissions or owner; deny-only entries, such as those macOS places on home folders, are accepted. The vault derives its passphrase wrapping key with Argon2id using 128 MiB memory, 3 iterations, 4 lanes, and a 32-byte output. A newly chosen passphrase, at `vault init`, `jig init`/`adopt --write` vault setup, the TUI, or `vault passphrase change`, must be at least 16 UTF-8 bytes and must be estimated by the pinned zxcvbn 3.1.1 estimator to need at least 2^40 guesses; rejections use one value-free message and never print the candidate, its estimate, or matched patterns. The estimate is guesswork rather than a measured entropy guarantee or crack-time promise: it considers only the first 100 Unicode characters (keys still derive from every byte), and its date and year scoring uses the current UTC year, so a date-bearing passphrase near the threshold can be judged differently in a later year. Existing passphrases are never revalidated: unlock, migration, backup, and restore keep working with credentials chosen under the earlier 12-byte floor. `jig init` and `jig adopt --write` capture an automation-supplied passphrase before rendering but check it only once they know they will initialize a new vault, so bootstrap that reuses an existing vault (adoption, or a forced `init` that keeps an existing `[vault].scope_id`) never revalidates that vault's credential; a rejected new credential is reported after repo files are written, with the `jig vault init` recovery step. Passphrases are byte-exact after UTF-8 capture: Jig does not trim whitespace, strip trailing newlines, normalize Unicode, or otherwise rewrite prompt or environment input. Terminal use prompts for hidden passphrase entry. Without a terminal, Jig reads the unlock passphrase from an operator-provided `JIG_VAULT_PASSPHRASE`; `vault passphrase change` requires both that variable and `JIG_VAULT_NEW_PASSPHRASE`, with no environment/prompt mixing. Successful capture removes both reserved variables before vault children can start, and `jig init` and `jig adopt --write` also clear both before rendering repository files. This is best-effort process hygiene and does not prove the OS or C runtime overwrote every previous environment backing byte. Command-line passphrases are intentionally unsupported because they leak through shell history and process listings.

Operator-managed automation must provide `JIG_VAULT_PASSPHRASE` to every non-interactive command that unlocks the vault, including list, read, inject, exec, run, audit, import, rotation, and backup/restore. Provide it to the vault command itself: an outer non-vault Jig command withholds it from its children (see [passphrase withholding](#passphrase-withholding)). `vault tui` may consume it once as its initial interactive credential; successful capture removes it before the TUI worker starts. `vault status` is the only vault command that does not require the passphrase. `vault status` is a non-creating probe: it refuses a symlinked vault home, but it does not create missing directories or tighten permissions. Its `exists` and `vault_file_exists` fields report whether `vault.json` exists, not whether the vault home directory exists. Its nullable `format_version` is read from the unauthenticated public header without a passphrase: it is discovery metadata, not proof of integrity or freshness, and is null when the file is absent, unreadable, or malformed. `info` (as `capabilities.vault_format_version`) and doctor's vault check report the same unauthenticated value; the TUI shows a format version only after unlock, from authenticated state. `vault status` reads `pending_transaction` from the rollback witness the same way, without a passphrase, lock, or write. None of these reports verifies rollback; only authenticated commands check the witness.

Passphrase entry is an operator step. When an AI agent or other automation without a terminal reaches a command that needs a passphrase, Jig fails with value-free guidance instead of waiting: the operator runs the exact command in a terminal (stdin and stderr attached to an interactive terminal) and enters the passphrase at the hidden prompt, or provides `JIG_VAULT_PASSPHRASE` to automation they run outside the agent session. Agents and automation must never request, print, store, or choose a vault passphrase, and must not set `JIG_VAULT_PASSPHRASE` or `JIG_VAULT_NEW_PASSPHRASE` themselves through inline `VAR=value` prefixes, exports, or `.env` files.

A retry of a recorded format 3 initialization or passphrase change authenticates its recorded credential even if today's strength estimate rejects that credential. CLI initialization, bootstrap vault setup, and CLI/TUI passphrase-change forms defer that decision to the core. The TUI initialization form still checks strength early; a home with a recorded pending init is presented as initialized and recovers through unlock. Neither retry authorizes a fresh weak credential. The passphrase-change policy exception completes only the matching recorded rotation; it cannot finish an unrelated transaction or discard an orphan journal. Initialization retains the general recovery path: it can authenticate and complete another pending operation before reporting that the vault already exists, and discard a proven orphan journal before rejecting a fresh weak credential.

`scripts/jig vault passphrase change` fully reseals a version 2 or 3 vault with a new salt, current KDF parameters, and fresh nonces while retaining the vault ID, fields, and timestamps. On a version 3 vault it also rotates the data-encryption key: all state is resealed under a fresh key, so a key recovered from an earlier copy of the vault file cannot decrypt the new one. Rotation is not revocation. The audit key stays the same, so a compromised audit key is not repaired; earlier copies of the vault file and earlier backups remain decryptable with the passphrase they were made with (the rollback witness refuses an older copy on this profile but cannot make it unreadable); and values revealed before the change may themselves need to be rotated at their source. A version 2 vault keeps its earlier behavior and rewraps the unchanged data-encryption key; run `vault migrate --to 3` to get key rotation. Interactive use asks for current, new, and confirmation; operator-managed automation provides both reserved environment variables. If a crash makes the reported result uncertain, try the new passphrase first and then the old before attempting another mutation; atomic replacement leaves one complete envelope authoritative.

### Rollback witness and recovery

All authenticated vault operations require a writable per-user `~/.jig/vault-witness`, even for format 1 and 2 vaults and when `--home` or `JIG_VAULT_HOME` selects a different writable vault location. The shared target and vault-ID locks serialize legacy operations with migration of another copy, so an unavailable witness fails closed instead of bypassing those locks. In containers or automation, the operator must provide a writable user profile as well as the vault home. `vault status` remains read-only and does not create the witness.

Format 3 vaults are checked against a per-user rollback witness in `~/.jig/vault-witness`, independent of which vault home is selected. For each witnessed vault ID it records the committed generation, a digest of the exact encrypted vault file, and the audit MAC of the event that committed that state. Authenticated commands refuse an older copy (a rollback), a different copy at the same generation (a fork), a newer copy without a transaction recorded by this witness (an unwitnessed fork), and an older-format copy of a witnessed ID (a replay). The first authenticated use on a profile enrolls the vault. The witness protects previously witnessed history only while it survives: rolling back the whole profile, deleting or replacing the witness, same-user or root compromise, forged events made with a compromised audit key, and truncating audit-only events after the last state change are outside this guarantee, and format 1 and 2 vaults are not witnessed. The witness is not a remote authority. Never delete it to get past an error.

Use one persistent user profile and its witness for a vault's ongoing operations. Independently enrolled profiles do not synchronize their checkpoints or locks: after one profile changes a shared vault, the other refuses its newer state. This also applies to containers, automation with a different home directory, and copies synchronized between machines. Run automation under the vault's owning profile, or give a separate profile its own separately initialized vault and storage. Merely providing another writable profile does not make concurrent sharing supported; copying, synchronizing, or bind-mounting the witness is not a supported setup procedure.

The witness retains checkpoints and lock files for previously used vault IDs and homes. Authenticated access scans all published records to detect pending transactions, including those whose journal is missing; output to an existing file also scans witness entries to reject hard-link aliases. These scans stream the directory, keep memory bounded independently of history, and have no lifetime entry-count limit. Time and filesystem work still grow with retained history. File-size limits, record validation, and failures to enumerate the directory remain fail-closed. There is no supported history-pruning operation: never delete records, journals, or lock files to speed up a scan or bypass an error. Use the source tree's isolated test-support build for throwaway vault tests as described in `AGENTS.md`; automation should reuse its owning profile and vault rather than continually enroll disposable vaults in an operator's witness.

If profiles have already diverged, recovery is an operator task. On a profile that still authenticates the intended current vault, create an encrypted `vault backup create` archive. On the refusing profile, use `vault backup restore` with that archive and its passphrase to an absent target, then verify the recovered contents before directing consumers to that home. Keep the original home and witnesses intact. Restore advances only the receiving profile's witness and fences older copies there; it does not synchronize other profiles. If no profile can authenticate the intended state, stop and preserve the vault and recovery data for investigation. Agents must ask the operator rather than changing homes or witness files themselves.

Every format 3 state change records a transaction in the witness before touching the vault. If a command is interrupted after that point, `vault status` reports `pending_transaction: true`, and any authenticated vault command for the home finishes the recorded change; nothing is rolled back. A pending passphrase change finishes only with the new passphrase. An interrupted `vault init` resumes when retried with the same passphrase. An interrupted restore finishes when the same archive is restored again or when any authenticated command opens the target with the backup's passphrase, even after the archive is gone; a restore of a different archive with the same vault ID is refused. Private outputs such as backups, reads, and injections refuse destinations inside the witness. Recovery data is never discarded while the witness still records the transaction: a damaged transaction record that a pending change still needs makes authenticated commands for that home fail instead of being cleaned up.

The durable pending marker is the commit point. A write error can occur after the marker is published but before its directory sync succeeds; the command then reports that the change may have been recorded. Preserve the recovery data and follow the retry guidance. For a passphrase change, keep both passphrases and retry with the same current/new pair; recovery of a visible pending change requires the new passphrase. In the TUI, lock and unlock with the new passphrase if the change is pending. A journal left before any marker is an orphan, not a pending change: status does not advertise recovery, and an uninitialized vault still offers initialization in the TUI. Retrying the original operation discards the orphan under the transaction locks. Initialization at an absent target also discards an orphan restore journal and prepares a new private home, without deleting the abandoned restore staging. A marker whose journal is missing still reports pending and fails closed when authenticated recovery cannot finish it.

Existing-file output checks scan witness files for protected hard links. If a concurrent transaction removes or renames an entry during inspection, the check restarts the complete scan up to a bounded attempt limit. Continued churn fails closed with retry guidance; it never authorizes an output based on an incomplete scan.

`vault backup restore` of a format 3 archive, or of a format 2 archive whose vault ID is already witnessed as format 3, is explicit recovery: it may restore older content, reseals it under a fresh vault key, and lands at a generation above both the archive and the witness, so every other copy of that vault ID becomes stale and is refused afterwards. The result reports `other_copies_stale: true`, and a format 2 archive restored this way becomes format 3, reported as `source_format_version: 2`. A format 2 archive whose vault ID is not witnessed restores as format 2, as before. The restored vault opens with the passphrase the backup was created with: a passphrase change made after that backup is not carried over, so change the passphrase again after restoring if the backup's passphrase is no longer trusted. A restore never overwrites an existing directory; if the target becomes occupied while a restore is pending, the operator moves the occupant aside and retries. Once a restore has recorded its transaction, its encrypted staging directory (a hidden `.jig-vault-restore-*.tmp` directory beside the target) is never deleted automatically: an interrupted restore that a later command abandons leaves that directory behind for the operator to inspect and remove, and a new restore uses fresh staging.

A malformed, unreadable, or misfiled published witness record can block authenticated operations for every vault on that user profile, including format 1 and 2 vaults. Status and TUI startup also fail when their shared discovery scan encounters it. The scan diagnostic identifies the offending record path without printing its contents. The operator must preserve the vault, witness, and recovery data and investigate the reported record; if help is needed, follow the security reporting guidance in `SECURITY.md`. Never delete or edit witness records to bypass the refusal. Agents must ask the operator.

### Passphrase withholding

Only `vault` subcommands, and `jig init` or `jig adopt --write` when they set up the vault, keep `JIG_VAULT_PASSPHRASE` and `JIG_VAULT_NEW_PASSPHRASE`. Every other Jig command removes both from its own environment right after argument parsing, before launcher validation, repository loading, or any child process. Configured checks, `jig run` actions, `scripts/jig dev` apps, `proxy run` commands, bootstrap commands, loop and Codex workers, agent launches, and doctor probes therefore never inherit the passphrase, even when the operator exported it in the invoking shell. The commands that keep the variables hold them only until their capture point; the launcher validation, repository-scope application, and vault preflight that run before capture start no child processes. Withholding controls only the environment Jig passes on: it does not unset the variable in the invoking shell, and while a Jig process runs, same-user processes can still read the environment block it started with (for example through `/proc/PID/environ` on Linux). It is process hygiene, not an isolation boundary.

When it removes either variable, Jig sets the non-secret marker `JIG_VAULT_PASSPHRASE_WITHHELD=1` for its children. A nested non-interactive vault command that finds the marker and no passphrase adds a value-free note to its passphrase-unavailable error that explains the withholding and asks the operator to run the task directly through `vault exec`, outside recording Jig runners. It warns against wrapping `scripts/jig check`, `scripts/jig run`, `scripts/jig dev`, or an agent launch, and tells a Jig-launched agent to ask the operator to run the vault command in a terminal. The marker is ignored whenever a passphrase is present.

This is a compatibility break for configured targets, actions, dev apps, and Jig-launched agents that ran `scripts/jig vault ...` non-interactively and relied on a passphrase exported to the outer Jig command. Run the underlying task directly with `scripts/jig vault exec --env-file .env.jig -- TASK_COMMAND` from the operator's terminal or operator-managed automation, outside the recording runner. Do not wrap `scripts/jig check` or `scripts/jig run` in `vault exec`: a failing target can persist secret-bearing stdout or stderr in `.agent/state/runs.jsonl` before the outer wrapper redacts terminal output. Direct vault execution does not create Jig run records; its redaction does not protect files written by the task itself. Do not wrap `scripts/jig dev` this way; `vault exec` gives its child pipes instead of a terminal and does not coordinate interrupt-driven app shutdown. Do not wrap an agent launch either: every resolved value would land in the agent session's environment, where every tool the agent runs can read it. A Jig-launched agent that needs the vault asks the operator to run the vault command in a terminal.

### Coding agents

Full-footprint renders add a Vault section to the managed block of the root `AGENTS.md`, and its Start Here bullet excepts vault setup from doctor's next step; `jig update` refreshes that block in existing repositories. The section treats the vault and its passphrase as operator-owned. Agents may run only `scripts/jig vault status` and, when the operator has already provided `JIG_VAULT_PASSPHRASE` to the session, `scripts/jig vault exec --env-file REFS_FILE -- COMMAND` with the refs file the operator provided and the task's command; `vault run` with the operator's references is the constrained alternative for short non-interactive commands. Every other vault subcommand is operator-only. Agents never pass `--home` or `--global`, set `JIG_VAULT_HOME`, delete, move, or edit the rollback witness or its journals, handle the passphrase, create or edit refs files, wrap commands that print, encode, or transmit injected values, or write revealed values to files, and they stop and ask the operator when a credential is unavailable. Vault errors likewise mark recovery that passes `--home` or moves, renames, or removes vault directories as an operator step. These rules override any Jig next step, such as from doctor or `info --commands`, that suggests vault setup.

The rules are guidance, not an enforcement boundary. A passphrase exported into an agent session is visible to every process the agent starts, not only to vault commands. Jig withholds it from every non-vault Jig command and its children (see [passphrase withholding](#passphrase-withholding)), but it cannot hide it from the agent's own shell or other tools. Linked Git worktrees, including agent task worktrees, share the main checkout's vault unless they keep their own vault from an earlier Jig version, while the managed `.gitignore` keeps refs files such as `.env.jig` ignored because `vault exec` env files may contain literal values; copy the operator's refs file into a worktree unchanged rather than committing it. Minimal renders and clients that do not read `AGENTS.md` carry no vault guidance.

### Keyboard-first Vault manager

`scripts/jig vault tui` opens one resolved repo, global, or explicit-home scope for the lifetime of the process. It requires terminal stdin/stdout, rejects `--json`, and keeps the selected scope visible. The browser shows canonical items/fields and unrepresentable legacy entries using authenticated metadata. Non-secret text values appear in Details without Peek (up to 4 KiB of source, with control characters and backslashes escaped); focus Details and use ↑/↓, PageUp/PageDown, or Home/End to scroll overflowing content. Concealed and legacy values stay hidden. Text input is visible in forms and in CLI `field set --text` prompts. Version 1 vaults remain browsable and revealable but are read-only until the deliberate `m` migration to version 3; version 2 vaults also offer `m`, with a confirmation naming both versions. Versions 2 and 3 support create/replace, kind changes, field and item renames, typed-confirmation deletion, legacy conversion, 1Password import preview/commit, private backup, passphrase rotation, verified Activity/audit views, and Linux and macOS absent-home restore from the Tools palette. Private-output actions (field export, 1Password destination installation, and backup creation) are available only on Unix; Peek and passphrase rotation remain portable. Import previews show authenticated prior-to-proposed field kinds. Ordinary commits require exact `IMPORT`; a batch that replaces any concealed field with text requires exact `IMPORT TEXT` because the replacement will no longer be an output-redaction needle for `vault exec`.

`x` exports the selected canonical field through the same hardened private-file sink as `vault read --out-file`; an existing regular file requires explicit overwrite. Legacy values must first be converted because the core has no legacy plaintext accessor. `p` is an explicit controlled Peek: after a warning and exact `PEEK` confirmation, Ratatui drawing stops and the audited reveal writes directly to a terminal-safe escaping sink. It displays at most the first 4 KiB of source bytes, escapes controls, invalid UTF-8, backslashes, and directional-format characters, waits for one key or ten seconds, clears the alternate screen, and then redraws metadata. Printable bytes in that window are intentionally disclosed; terminal scrollback, tmux/screen, SSH infrastructure, and screen recording remain external sinks that Jig cannot revoke.

The TUI retains only a process-local credential, reopens and authenticates current state for every operation, permits one owned operation at a time, and joins in-flight work before lock or terminal restoration. `L`, five minutes without keyboard/paste input, authentication loss, audit failure, signal shutdown, and ordinary exit drop the credential and pending protected forms. There is no clipboard/OSC52 integration, unlock daemon, remote synchronization, or cross-scope navigation. `vault exec`, `vault run`, and `vault inject` remain separate CLI workflows because they own child-process and raw streaming semantics.

### Reveal, injection, transparent execution, and import

`scripts/jig vault read jig://ITEM/FIELD` writes the field's exact bytes without adding a newline. Interactive terminal output is refused unless `--reveal` is explicit. `--out-file` uses a private, no-symlink, atomic destination and refuses replacement unless `--overwrite` is present. The destination must be outside the selected vault home and must not be a hard-link alias of that vault's `vault.json` or `audit.jsonl`; these checks are repeated immediately before installation. `vault inject --in PATH` applies the same sink rules while replacing only `{{ jig://ITEM/FIELD }}` placeholders; `--in -` is the explicit stdin spelling. Template input and rendered output are each bounded at 16 MiB. Both raw commands reject global `--json`, keeping revealed bytes out of structured responses and receipts. Exact stdout is portable; private file sinks currently require Unix filesystem guarantees. On macOS, a private file sink clears every ACL entry, including inherited ones, from its staged file before writing it, rechecks that file and its directory immediately before installation, and refuses a destination directory whose ACL lets another user add or remove its entries, delete or rename it, or change its permissions or owner; deny-only entries are accepted.

`scripts/jig vault exec --env-file FILE -- COMMAND...` parses a bounded restricted UTF-8 dotenv file before passphrase capture. The source must be a non-symlink regular file; FIFOs, devices, directories, and other special files are rejected without waiting for a producer. It accepts blank/full-comment lines and exact `NAME=VALUE` assignments with a documented small quote/escape grammar, rejects duplicates, interpolation, substitution, NUL, malformed references, and assignments to either reserved passphrase variable, and rejects `--env-file -` so stdin remains inherited by the child. A decoded whole value of `jig://ITEM/FIELD` binds that field; any other accepted value is a literal. Jig invokes the command directly without a shell, inherits the ordinary environment and stdin, applies the file's assignments, removes the passphrase variables, independently streams/redacts stdout and stderr, imposes no timeout or output cap, and mirrors nonzero or signal status without appending a second Jig error. Only concealed referenced fields become redaction needles. `exec` is transparent process plumbing, not process-tree containment or a sandbox.

`vault exec` forwards and flushes available output without waiting for a newline or a fixed buffer to fill. Redaction retains only a trailing sequence that could still become a concealed value or one of its encoded forms; that sequence is released or redacted once subsequent bytes resolve the match, or at end of stream. The child sees pipes for stdout and stderr, so programs that buffer their own output may still need their native unbuffered-output option.

`scripts/jig vault import onepassword --env-file SOURCE --item ITEM --out-env DESTINATION` is a one-time conversion tool, not synchronization. Its source must be a non-symlink regular file and uses the same restricted dotenv grammar. A decoded whole `op://VAULT/ITEM/FIELD` or `op://VAULT/ITEM/SECTION/FIELD` value is resolved by exact direct argv `op read --no-newline REF` with null stdin and bounded output; raw `op` diagnostics are never surfaced. Resolved values become concealed fields, literals become encrypted text, and the destination contains only `NAME=jig://ITEM/NAME` assignments in stable source order. `--dry-run` validates paths and input, invokes no `op`, unlocks the version 2 or 3 vault read-only, and reports create/replace metadata without mutation. Normal import resolves every external value before one atomic vault batch. Existing fields need `--replace`; an existing destination needs `--overwrite`. If final destination installation loses a race after the vault commit, Jig explicitly reports that the import succeeded and prints a safe exact rerun using `--replace --overwrite`. Private destination installation uses the same private file sink as `vault read --out-file`, including its macOS ACL handling, and currently requires Unix filesystem guarantees, so other platforms fail before passphrase capture or `op` execution.

The vault file is encrypted at rest with a passphrase-derived wrapping key and a random data-encryption key. Field and secret listing commands return names, kinds, lengths, and timestamps, never values. `scripts/jig vault field set REF` defaults to hidden UTF-8 terminal entry without a trailing newline; `--value-stdin` is the byte-exact automation path. Concealed values must be between 4 bytes and 1 MiB so redaction can match them safely; text values may be empty and are bounded at 1 MiB. The compatible `scripts/jig vault secret set NAME` has the same input modes and always writes a concealed field on version 2 or 3. Piped input stores bytes exactly, including a trailing newline from `echo`; use `printf` when a newline is not part of the value. Non-interactive set commands without `--value-stdin` fail instead of waiting for input.

`scripts/jig vault run --env VAR=SOURCE -- <command>` resolves each source, either a legacy secret name or a canonical `jig://ITEM/FIELD` reference in the selected vault, starts a child process with a cleaned environment plus the requested secret variables, captures stdout and stderr, and redacts known forms of every injected value of at least 4 bytes, regardless of field kind, before returning JSON. On Unix, `scripts/jig vault run --file VAR=SOURCE -- <command>` writes each requested secret to a private temporary file with mode `0600`, injects the file path as `VAR`, and removes the temp directory when the brokered process exits normally through Jig; abrupt process termination such as `SIGKILL` can leave temp files behind for OS temp cleanup. Non-Unix platforms reject `--file` because Jig cannot guarantee equivalent secret-file permissions there; use `--env` or a platform-specific wrapper instead. Environment injection necessarily gives the standard library and child process an OS-owned environment copy that Jig cannot zeroize afterward. File delivery keeps the value out of the environment but still gives the child filesystem access to the secret bytes while it runs. Each captured stream is capped at 1 MiB; exceeding the cap fails the brokered run instead of buffering unbounded output. The cleaned environment preserves only a small allowlist of process basics and locale variables, not arbitrary `LC_*`, `SSH_AUTH_SOCK`, `XDG_*`, or `TZ` variables; the child uses the preserved `PATH` inherited by the `jig` process to resolve command names. `vault run --env` and `vault run --file` reject mappings that would overwrite preserved environment variables such as `PATH`, `HOME`, `TMPDIR`, or locale variables. The broker does not sandbox the child's filesystem view. Environment variable names must match `[A-Za-z_][A-Za-z0-9_]*`.

`vault run` buffers the child process' full stdout and stderr before displaying them because redaction is applied to the captured output. This keeps the constrained broker deterministic but means long-running commands do not stream output. Brokered execution has a 30-minute wall-clock deadline. On Linux and macOS, Jig starts the command as an isolated session/process-group leader and observes its exit without reaping until the owned group has been terminated. Targets without a retained process-tree identity reject brokered execution before the command starts. On macOS, a process-group `EPERM` result remains unverified until an atomic membership snapshot finds the exact exited leader as the sole member; any additional or unclassifiable member makes cleanup fail closed. Leader exit also ends remaining owned descendants, and success requires complete EOF from both captured pipes. A descendant that deliberately escapes Unix process-group ownership can make capture fail as incomplete, but `vault run` is not a sandbox and cannot revoke secrets or reliably terminate a process that intentionally escapes the supported ownership boundary; only run trusted commands and do not daemonize from a brokered invocation. Redaction can allocate intermediate output buffers that are not zeroized; it is a safety net for displayed output, not an in-memory secrecy boundary. The child is non-interactive: stdin is closed/null, so commands that prompt for input should fail or remain blocked until the run deadline instead of asking the operator. A non-zero child exit is returned in the JSON result and the Jig CLI exits with that child status code, clamped to the portable process-exit range after vault runtime values have unwound through `main`. On Unix, signal-terminated children report both `exit_signal` and shell-style `128 + signal` status.

On Linux, vault cleanup retains one absolute deadline through the full procfs scan and its live-or-empty result proof. A late iterator, fallback membership lookup, or final classification therefore fails closed instead of declaring the secret-bearing process tree clean after the budget expires.

### Encrypted backup and absent-home restore

`scripts/jig vault backup create --out FILE` packages the exact version 2 or 3 vault file and audit log inside a separate encrypted envelope protected by the vault's current passphrase. The backup has a fresh salt and nonce, exposes no plaintext field values or audit records, and remains tied to the passphrase used when it was created even after the live vault is rekeyed. Choose a private destination outside the repository and never commit the backup. Creation refuses an existing file unless `--overwrite` is explicit. The backup is written through the same private file sink as `vault read --out-file`, including its macOS ACL handling, and private backup creation currently requires Unix filesystem guarantees.

From a destination checkout configured with `[vault].scope = "repo"`, `scripts/jig vault backup restore --in FILE` restores into that checkout's automatically selected repo-scoped vault home. Jig creates a missing private vault-base and `scopes` parent chain while keeping the selected vault home itself absent. This is the normal machine-to-machine relocation path. Before restoring, run no destination vault command other than the non-creating `vault status`; commands that resolve a missing vault home create it and therefore make it ineligible as an absent restore target.

Without repo-scoped vault configuration, pass `--global` to choose the legacy user-level vault deliberately, or pass `--home NEW_HOME` to restore into a specific recovery or test location. Omitting both continues to select the legacy user-level vault for contract-v4 compatibility; changing that default to fail closed requires a future contract epoch.

Restore validates and decrypts a bounded regular backup, verifies its embedded vault and audit chain, appends a restore event in private sibling staging, and atomically publishes only when the complete target home is absent. It never restores over an existing directory, even an empty one, and never reads backup bytes from stdin. Missing parents are created one component at a time, explicitly restricted and verified as owner-only independently of the process `umask`, after existing ancestors are checked for symlinks. Each new directory and its containing directory entry are synced before restore proceeds, so a successful fresh-machine restore does not rely on unsynced parent creation. Every existing directory on the path, not only the creation boundary, must be owned by the current user or root, and a group- or other-writable one is rejected unless it has the sticky bit and is owned by the current user or root; sticky protection prevents other writers from renaming the newly owned entry, while excluding an untrusted directory owner that retains rename authority. Another user who could rename any directory on the path could otherwise move the restored subtree away. These checks run before any parent is created, and the complete path is rechecked after parent preparation, before staging, and before installation. Parent preparation intentionally occurs before passphrase capture, and verified empty parents remain after a cancelled prompt, wrong passphrase, authenticated archive failure, or later restore failure; the selected vault home stays absent, retry remains safe, and automatic rollback cannot race another process that started using the prepared directories. Remove such parents manually only after confirming they are empty and not in use. Restore is supported on Linux and macOS, which provide the required atomic absent-directory installation (`renameat2` with `RENAME_NOREPLACE` and `renamex_np` with `RENAME_EXCL`); other targets, and filesystems that cannot install without replacement, fail closed. On macOS, fixed system aliases such as `/var` and `/tmp` resolve to their `/private` locations before ancestor checks, the reported vault home is that physical path, and restore refuses any path that crosses a volume mounted to ignore file ownership, including a nested mount above the target, because owner checks prove nothing there. Because macOS access control lists apply independently of mode bits, restore clears every ACL entry, including inherited ones, from the parents, staging directory, and files it creates before writing contents, rechecks the staged files before installation, and refuses any existing directory on the path whose ACL allows another user to add or remove its entries, delete or rename the directory itself (which macOS honors even inside a sticky directory), or change its permissions or owner. ACLs on higher directories are read without opening them, so a directory the user can traverse but not list remains usable. Deny-only entries, such as those macOS places on home folders, are accepted. Platform and volume refusals happen before passphrase capture or target creation. Verify the restored vault with `scripts/jig vault audit verify` before use.

### Local audit limits

Vault operations append local HMAC-chained audit events. Audit details record field names in cleartext, so names should be operational labels rather than sensitive values; path-like names using `/` or `.` appear in the JSONL audit log. `scripts/jig vault audit verify` recomputes the chain and fails if existing event contents or links were edited. This is local tamper-evidence, not remote or independent evidence: someone with the vault and passphrase controls the audit key, and for format 1 and 2 vaults someone who can roll back or delete both local vault files can also remove later records, so detecting deletion, truncation, or rollback requires an externally retained checkpoint or backup. Format 3 vaults are also checked against the [rollback witness](#rollback-witness-and-recovery) within its limits, which exclude audit-only events after the last state change, whole-profile rollback, and a deleted or replaced witness. A format 3 vault's audit key is its audit root, which stays the same across migration, passphrase changes, and restore, so changing the passphrase does not replace an exposed audit key. The audit log has no rotation or archival mechanism, so each operation increases future verification work and very large logs will make append and verify slower.

Format 1 and 2 vault mutations append audit intent before saving the new state, so a crash can leave audit leading state but should not leave state leading audit. Format 3 state changes instead record a transaction in the rollback witness before touching the vault, so an interruption leaves either the previous state or a recorded change that the next authenticated command finishes (see [Rollback witness and recovery](#rollback-witness-and-recovery)). A hard crash during audit append can leave a torn final line; verification reports `torn_tail_bytes`, and the next append truncates only that unterminated tail before adding a new event with `truncated_torn_tail_bytes` in its audit details. Authenticated vault operations, including reads and legacy-format access, acquire advisory locks in target-path, home, then vault-ID order, with a 30-second ceiling for each acquisition. Copies in different homes that share a vault ID therefore contend on the same witness lock. Recovery at an absent restore target holds the target and recorded vault-ID locks through the entire operation; the target lock also excludes access to the newly installed home. Read-only status discovery takes no locks. Unlocking derives an Argon2id key each time, so tight loops of vault commands intentionally pay that local KDF cost instead of caching unlocked key material. There is no unlock rate limiter or lockout counter; the KDF is the local offline-guessing cost control, not an online account-protection system. `vault run` and `vault exec` release the vault lock while the child runs, so concurrent operations may interleave start and finish/failure events; correlate them by run ID rather than adjacency. If Jig is killed after a start event, that event can remain unmatched. Parent directories are fsynced after atomic writes and audit creation. Vault home canonicalization is intentional: Jig hardens the resulting vault tree and the first existing creation ancestor, not every ancestor above a user-selected path. An interrupted `vault init` is finished by rerunning it with the same passphrase. An `audit.jsonl` without `vault.json` and without a recorded init, such as one left by an earlier Jig version's interrupted init, still makes `vault init` fail closed; preserve the vault home and ask the operator to investigate before retrying.

This is a blast-radius reducer, not a sandbox. Once a child process receives a secret in its environment, that process can use or disclose it. The redactor is a backup control for accidental output, not a guarantee against malicious transformations or side channels.

Useful commands:

- `scripts/jig vault init`
- `scripts/jig vault tui`
- `scripts/jig vault status`
- `scripts/jig vault migrate --to 3`
- `scripts/jig vault field set jig://Production/RESTIC_PASSWORD --value-prompt`
- `printf '%s' 'local' | scripts/jig vault field set jig://Production/MODE --text --value-stdin`
- `scripts/jig vault field list jig://Production`
- `scripts/jig vault read jig://Production/RESTIC_PASSWORD | command`
- `scripts/jig vault inject --in config.template --out-file config`
- `scripts/jig vault exec --env-file .env.jig -- command`
- `scripts/jig vault import onepassword --env-file .env.op --item Production --out-env .env.jig`
- `scripts/jig vault passphrase change`
- `scripts/jig vault backup create --out ../ExampleProject-vault.backup`
- `scripts/jig vault backup restore --in ../ExampleProject-vault.backup` (from a repo-scoped destination checkout)
- `scripts/jig vault backup restore --in ../ExampleProject-vault.backup --home restored-vault` (explicit recovery location)
- `scripts/jig vault audit verify`
- `scripts/jig vault secret set api_token --value-prompt` (compatible concealed-field vocabulary)
- `scripts/jig vault run --env TOKEN=jig://Production/TOKEN -- command`
- `scripts/jig vault run --env TOKEN=api_token -- sh -c 'printf "%s\n" "$TOKEN"'`
- `scripts/jig vault run --file TOKEN_FILE=api_token -- sh -c 'cat "$TOKEN_FILE"'`

## Generated Contract

The compatibility policy for generated CLI commands and `.agent/jig-contract.json` is defined in [Public Contract](./public-contract.md).

`scripts/jig` is the stable command surface for generated repos. It exposes configured project checks as:

- `scripts/jig bootstrap`
- `scripts/jig check fmt`
- `scripts/jig check clippy`
- `scripts/jig check test`
- `scripts/jig check test-locked`
- `scripts/jig check contract`

When `sqlx_enabled` is `true`, it also exposes:

- `scripts/jig check sqlx`

When Go/PostgreSQL migrations are configured, or when SQLx uses `rust_migration_layout = "flat_migrations"`, it also exposes:

- `scripts/jig migration add NAME`

When both `sqlx_enabled` and `schema_dump_enabled` are `true`, it also exposes:

- `scripts/jig check schema`
- `scripts/jig sqlx schema dump`

Contract 6 implements `migration add` as a native action; custom command
runners deliberately do not receive the migration-name argument. The legacy
`migration_add_command` extension remains available only through contract 5.

`scripts/jig check schema` is a read-only freshness gate. It requires
`SCHEMA_DOCS_DIR` to be clean and reruns the owning component's `schema-dump`
action in a disposable snapshot of the current repository, resolving that
action's command key through `[commands]` and preserving its working directory
and environment. Pre-v6 contracts use the legacy `schema_dump_command` binding.
The check reports any drift without letting the generator write to the live
worktree. The snapshot includes current tracked and
staged content, non-ignored untracked files, ignored `.env`/`.env.*` files under
directories that are not themselves ignored, and
the working trees of initialized local submodules; unrelated special untracked
files are ignored, while untracked symlinks are recreated without following
them. In a repository with commits, Git materializes the tracked/staged snapshot
as an unreferenced, garbage-collectable object without moving refs or changing
the live index or worktree; the explicit file overlay supplies untracked inputs.
Use `scripts/jig sqlx schema dump` to apply the generated update.
`SCHEMA_DOCS_DIR` defaults to `docs/schema`, must remain repository-relative,
and is included in the generated default verification profile.

The legacy `scripts/jig migration-add NAME`, `scripts/jig sqlx migration add NAME`, and `scripts/jig schema-dump` paths remain accepted as compatibility shims. New migration automation should use `scripts/jig migration add NAME`; SQLx schema commands remain under `scripts/jig sqlx schema ...`. Every migration-add path rejects `versioned_artifacts` repositories before creating files.

### Runtime release pins

With the updated generated installer, commit `.jig/runtime-version` to select an
exact stable crates.io release independently of `_src_path` and `_commit`:

```sh
mkdir -p .jig
printf '%s\n' '0.5.0' > .jig/runtime-version
scripts/jig --version
```

The file is project-owned; `jig update` preserves it. Older launchers need to be
updated to this installer before the pin takes effect. Keeping the pin outside
`.jig.toml` lets existing releases such as 0.5.0 run without encountering an unknown
configuration key. Do not add `runtime_version` to `.jig.toml`.

An older pinned release can run ordinary commands, but it may contain templates
that predate this pin. Before `scripts/jig update`, `adopt --write`, or
`init --force` writes to a pinned destination, the generated launcher checks its
selected binary for pin-aware support, even when invoked from another repository.
Help remains available, and pin-aware binaries report incompatible template
scripts during adoption previews. Release 0.5.0 is one runtime that cannot write
managed scripts this way.
Use a pin-aware binary directly, or select it for one command with
`JIG_DEV_BIN=/path/to/jig scripts/jig update`. The pin file remains in place
for normal runtime selection.

Launcher repair and embedded-template updates skip source-cache seeding when the
installer uses a release pin. Doctor also ignores existing repair seeds that
normal pinned launches do not use. Removing the pin restores source-cache
selection and its repair diagnostics.

Before applying managed files to a pinned repository, Jig also rejects staged
launcher or installer scripts that lack release-pin support. This includes
`update --recopy --force` from an older stored template commit. Select a
pin-aware template revision and retry; a newer runtime alone cannot make older
template output safe. Remove the pin only if you intend to return to
template-source runtime selection.

The installer requires the exact version and a successful contract/profile
compatibility probe. It first reuses a compatible cache or imports a matching
native `jig` executable from `PATH`. Otherwise it downloads the exact version's
`jig-VERSION-TARGET.tar.gz` and `.tar.gz.sha256` from the official GitHub Release.
It verifies SHA-256, extracts only a single regular `jig` executable, checks the
version and compatibility, then atomically publishes it under the cache lock.
Linux x86-64/ARM64 binaries require glibc 2.35 or newer; macOS x86-64/ARM64
binaries target macOS 13 or newer. Each asset includes all default features and
can serve either installation profile.

Older releases without the requested archive (HTTP 404), unsupported targets,
older/non-glibc Linux hosts, and hosts without `curl` retain the source fallback:
`cargo install jig-sh --registry crates-io --version '=0.5.0' --locked`, adding
`--no-default-features` for the runtime profile. Set `JIG_INSTALL_SOURCE=1` to
explicitly choose source installation; add `--refresh` to rebuild an existing
cache. Transport errors, missing checksums, checksum mismatches, malformed
archives, and incompatible downloaded executables fail visibly without invoking
Cargo or replacing an existing cache. Retry the download or explicitly select
source installation. It never falls back to Git.
An empty or malformed pin is an error. Remove the file to return to template-source
installation, or use the explicit `JIG_DEV_BIN` override for development.

Release executables live under
`.git/jig-tools/release-VERSION-contract-EPOCH[-runtime]/bin/jig`, with
`.agent/.cache/jig/` as the base when `.git` is not a directory. Full builds can
serve runtime requests after compatibility validation. Changing template
provenance does not invalidate a release cache. Changing the pin selects another
release; `--refresh` or `JIG_INSTALL_REFRESH=1` reinstalls the same pinned version.
`--resolve-only` never install or import a binary; run
`scripts/jig --version` first to prepare the cache.

Generated workflows that invoke Jig cache the runtime profile executable by
operating system, architecture, profile, pin content, and launcher/installer
content. Feature profiles use separate installation paths; lock files are not cached. A cold cache
downloads a verified release binary when available. Restoring the executable avoids downloading on later
runs; crates.io does not distribute precompiled Jig binaries.

### Generated runtime files

Generated repos also get these runtime-owned files:

- `.agent/jig-contract.json`
- `scripts/jig`
- `scripts/install-jig.sh`

The generated `scripts/jig` launcher embeds the contract epoch it was rendered for and executes only a binary whose private compatibility probe accepts that epoch plus the requested `default` or `runtime` profile. Ordinary commands then require that embedded epoch to equal `.agent/jig-contract.json` before the selected runtime strictly validates the complete repository contract; `doctor` and repair commands use the embedded epoch only for runtime selection so a malformed or missing manifest can reach its own diagnostic. Without a runtime release pin, repo-local cache directories are keyed by contract epoch and profile, while a source stamp inside each cache binds remote installs to the configured source and immutable `_commit` (or the legacy source tag for v2/v3) and binds local installs to their canonical source identity and relevant source-tree contents, including non-Git directories. Advancing `_commit`, editing local source, or switching its path within the same contract epoch invalidates the old stamp and refreshes the runtime; help and read-only resolution apply the same stamp check. Generated launchers are never accepted as runtime binaries through the explicit `JIG_INSTALL_ALLOW_PATH_BINARY=1` escape hatch. On first use the launcher may install a compatible runtime from the recorded template source and then exposes the configured command contract as:

- CLI commands such as `scripts/jig check fmt`

For help requests, the launcher first looks for an existing matching repo-local
binary so `scripts/jig --help` and nested `--help` calls stay fast after the
first install. On a cold checkout it prints an explicit first-run install
message before preparing the runtime needed to render command help.

It also provides runtime-owned commands, including maintenance of append-only memory under `.agent/state/*.jsonl`:

- `scripts/jig doctor`
- `scripts/jig doctor --json`
- `scripts/jig agent doctor`
- `scripts/jig agent doctor --json`
- `scripts/jig agent bootstrap`
- `scripts/jig codex homes`
- `scripts/jig codex homes --usage --json`
- `scripts/jig codex launch [HOME]`
- `scripts/jig codex launch HOME --dry-run --json -- [CODEX_ARGS...]`
- `scripts/jig codex resume SESSION_ID [--home HOME] -- [CODEX_ARGS...]`
- `scripts/jig codex resume SESSION_ID [--home HOME] --dry-run --json -- [CODEX_ARGS...]`
- `scripts/jig state summary`
- `scripts/jig state diagnose`
- `scripts/jig state restore --backup <backup-directory-or-manifest>`
- `scripts/jig state archive --before YYYY-MM-DD --dry-run`
- `scripts/jig state archive --before YYYY-MM-DD`

The former `scripts/jig work ...` commands were removed; every invocation fails
with an unrecognized-subcommand usage error and exit status 2. Validate changes
with `scripts/jig check COMPONENT:ACTION`; use `scripts/jig state summary` to
inspect run history. Jig no longer reads plans, sessions, or decisions, so plans
that were open at upgrade are not listed anywhere.

Checks and runs on contract v6 and later append run history to
`.agent/state/runs.jsonl`. This is local execution history, ignored by Git in
generated repositories. It supports run inspection, state summaries, and the UI;
it does not need to be committed. Jig no longer writes receipts or returns
`receipt_id`: loop occurrences record their evidence under Git metadata instead
(see [Loop evidence](public-contract.md#loop-evidence)). Read-only inspection
commands such as `state summary`, `status`, and `loop show` write nothing. The
removed `--no-receipt` and `--plan-id` options are rejected. Repo-mode scheduled
workers must leave the shared checkout clean, including nested run history.
Their additive `checkout.diagnostics` classifies
application changes and operational-state changes with bounded observations and
read-only inspection commands. See the
[validation context matrix](codex-task-operations.md#choose-the-checkout-deliberately)
before selecting validation commands for a worker prompt.
A target that times out, is cancelled, or fails records its conclusion in run
history along with the final 4,000 bytes of its stdout and stderr as
`output_tail`.

For an existing repository that tracks the journal, add
`.agent/state/runs.jsonl` to `.gitignore` in the Jig root (the directory
containing `.jig.toml`), then run from that directory
`git rm --cached -- .agent/state/runs.jsonl` and commit the tracking change.
This leaves the current checkout's history on disk. Preserve any needed history
in other clones before they pull that deletion commit. `jig update` refreshes
managed ignore rules but does not remove files from the Git index. Previously
committed journals remain in Git history.
`scripts/jig doctor` reports an optional `run_history` check in Git repositories.
It warns when the journal is tracked or not ignored and gives the migration
steps above. The check does not edit the journal, ignore rules, or Git index.

Use `scripts/jig state diagnose` for a read-only size and integrity report.
`ok` only means the command ran; the `integrity` object and `recommendations`
carry the findings. The report covers the legacy `receipts.jsonl`,
`sessions.jsonl`, `plans.jsonl`, and `decisions.jsonl` streams, which Jig no
longer writes or reads; keep them as history or remove them. It also includes
local disk usage from maintenance backups under `.agent/.cache/state-backups/`
and compressed run archives under `.agent/.cache/state-archives/`. The removed
`--deep` flag, which analyzed receipt payloads and joined receipts to run
history, is rejected. `state compact sessions` was removed. `state restore`
no longer accepts session or receipt backups from earlier runtimes. Those
backups remain under `.agent/.cache/state-backups/` as gzip JSONL and can be
extracted manually to recover their historical records.

Use `scripts/jig state archive --before ...` to shrink `runs.jsonl`; diagnosis
recommends it once the stream reaches 8 MiB.
`--before YYYY-MM-DD` is interpreted as a UTC cutoff date. Archiving never selects
nonterminal runs, and refuses while any known run is nonterminal so live byte
cursors remain valid. It writes whole run-event groups that ended before the
cutoff to a gzip JSONL artifact under ignored `.agent/.cache/state-archives/`,
and only then rewrites the active stream.
Before the rewrite, Jig also stores a complete stream backup with a checksum
manifest under `.agent/.cache/state-backups/`; `state restore --backup ...` can
therefore recover the stream's exact original physical order. A changing
run-journal restore refuses while any current run is nonterminal or any current
run worker still holds its lease; an identical checksum no-op remains safe.
Existing legacy files under
`.agent/state/archive/` are left untouched and reported by diagnostics.
`state export receipts` was removed, and the hidden `--include-runs` flag is
accepted but has no effect.

Maintenance backups and archives under `.agent/.cache/` are local, ignored
recovery aids rather than durable or off-machine backups. Copy an artifact to
durable storage before relying on it for long-term recovery. Human command
output reports the relevant recovery path, compressed size, checksum, and
whether active state changed.

These commands repair or reduce the current working-tree files only. They never
rewrite Git history, so blobs already reachable from commits remain until a
separate, deliberately coordinated Git-history cleanup.

Before an applying archive rewrite or restore, stop any Jig process
that was launched with an older runtime which wrote through a pre-opened state
file handle. Current runtimes coordinate through the repository state lock, but
a writer already queued on the legacy file inode cannot follow an atomic rename.
Diagnosis and dry-run archiving do not need this writer cutover.

Treat `.agent/.cache/state-backups/` as short-lived rollback storage: keep the
latest pre-rewrite backup until the repaired state has been verified, copy any
artifact needed for long-term recovery outside the ignored cache, then remove
obsolete cache artifacts. Keep selected run archives only for as long as
their historical evidence is useful. `state diagnose` reports backup and archive
bytes separately so this local cache does not become a second unbounded state
store.

The `jig-sh` source repository selects its routine harness runtime separately from the source being developed. Its committed `.jig/source-runtime-version` selects an exact released Jig version. On a cold checkout, a normal invocation copies the matching installed native `jig` executable from `PATH` after checking both that version and the required contract/profile compatibility. Generated repositories without `.jig/runtime-version` still require `JIG_INSTALL_ALLOW_PATH_BINARY=1` before reusing a binary from `PATH`. Repositories with a release pin import only the exact pinned version. The executable is cached under `.git/jig-tools/source-release-VERSION/bin/jig` (or `.agent/.cache/jig/source-release-VERSION/bin/jig` when `.git` is not a directory). Source edits do not invalidate this release cache. An unavailable or incompatible selected release reports a recovery command instead of compiling the changing checkout or downloading a runtime. Run `scripts/jig --version` once to prepare the cache. This source-repository policy does not change the source stamps used by generated repositories.

After preparing the cache, `python3 scripts/jig-source-runtime.py --info` reports `mode`, `release_pin`, `runtime_version`, `binary`, `profile`, and `contract_version`. Its mode identifies the selected release or an explicit development override. `JIG_INSTALL_REFRESH=1 scripts/jig <command>` reimports the exact selected release from the installed binary; it never advances the pin. Changing `.jig/source-runtime-version` is a deliberate runtime upgrade, independent of the source workspace's Cargo version.

Use `scripts/jig` for routine checks and other commands in the source repository. To exercise the edited implementation, use `scripts/jig-dev <command>`. It runs `cargo build --locked -p jig-sh --bin jig` incrementally with the normal default features, reads Cargo's reported executable path, and invokes the normal launcher with that artifact. Cargo target-directory and build-target configuration are respected, relative CLI arguments keep the caller's working directory, and a failed build never launches an older artifact. Build diagnostics go to stderr so JSON command output remains parseable. The required `verify` profile includes `repo:source-runtime-check`, which uses this entrypoint for current-source contract validation; run `scripts/jig check repo:source-runtime-check` for runtime, template, launcher, and build configuration changes, and CI exercises the same target.

`JIG_DEV_BIN` remains available to select an already-built `jig` binary explicitly. The installer resolves that path to an absolute path and requires its repository/profile compatibility probe to pass. A missing, non-executable, or incompatible override is a hard error. This override performs no build or freshness check; `scripts/jig-dev` replaces an inherited override with its fresh artifact. Avoid rebuilding that binary while a long-running `JIG_DEV_BIN` process, such as `jig proxy start --foreground`, is still active.

## SQLx Metadata Directory

This section applies only when `sqlx_enabled` is `true`.

Managed Rust workflows watch both `rust_migration_dir` and `rust_sqlx_metadata_dir` and expose the metadata directory as an absolute `SQLX_OFFLINE_DIR` for offline compilation. The upstream SQLx CLI 0.9 still checks `.sqlx` for `cargo sqlx prepare --check`. Because the Rust + React scaffold pins SQLx 0.9, its database variants require `.sqlx` and reject a custom metadata directory before creating the destination.

Adopted repositories may keep a different committed metadata directory when their SQLx version and build setup support it. Supply a project-owned `sqlx_check_command` that actually checks that directory; Jig preserves explicit command overrides rather than pretending upstream `prepare --check` supports a custom output path.

## Template Source

For portable shared repos, set:

```toml
template_source_url = "git@github.com:your-org/jig-sh.git"
```

When `template_source_url` is set, the renderer writes it into `_src_path` for portable update and install behavior. If it is blank, local template renders keep the local source path. At install time a usable recorded `_src_path` is authoritative, including a remote URL; `template_source_url` is only a fallback when that recorded source cannot identify a usable local or remote source. This keeps the source provenance that rendered the repository ahead of a later fallback setting.
