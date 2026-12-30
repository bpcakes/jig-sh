# Changelog

## v0.10.1 - 2026-12-30

### Changed

- Claude, Codex, and agy now balance `launch --auto` across accounts using
  weekly and five-hour quota per hour, plan weights and recent launches.
  Ties favor accounts without a five-hour limit.
  Only transient failures can retry twice before handoff. Real automatic
  launches and human previews report live progress on stderr even when piped.

### Removed

- macOS releases now require Apple Silicon.

## v0.10.0 - 2026-12-28

### Added

- Added `jig agy homes`, `launch`, and `resume` for Antigravity, including quota inspection, a profile picker, and automatic selection.
- Claude homes can now be excluded from `jig claude launch --auto` by creating
  an empty `.jig-no-auto` marker file inside the home directory. Excluded homes
  are skipped during headless `--auto` inspection, reported with
  `assessment.reason: "excluded"` in `--auto --dry-run --json`, and shown as
  `[excluded from --auto]` (`auto_excluded: true` in `--json`) in
  `jig claude homes`. When excluded homes leave no eligible candidate, `--auto`
  fails explaining the exclusion. Explicit `HOME` launches, the interactive
  picker, `jig claude homes --usage`, and `jig claude resume` remain available
  for excluded homes.

### Changed

- Git calls behind source checks, such as those `jig file-budget` makes, and
  `jig doctor` version probes no longer prove that every process they started
  is gone. Jig still kills anything such a probe leaves in its process group,
  but it skips the scan of the host's process list, so each call takes about
  10 ms instead of about 60 ms on a host with 7,800 processes. Check targets,
  resource probes, and workers keep the full proof, because a leftover process
  there could change what a check reports or hold a Cargo build claim.

### Removed

- Removed `jig setup`. After a full init or adoption, run `scripts/jig doctor`,
  bootstrap configured dependencies with `scripts/jig bootstrap`, and verify
  the harness with `scripts/jig check contract`. For missing Codex marketplaces,
  `scripts/jig agent doctor` lists the registration commands.
- Removed `jig state archive` and `jig state restore`. Existing archives and
  backups remain on disk as gzip JSONL. Use the runtime that created a backup
  if you need to restore it before upgrading.
- Removed `[work]` configuration in all contract versions. Before upgrading,
  remove the table and its subtables. Move selected checks into repository
  profiles and set `[repository] tracker = "beads"` on contract v9 if needed.
  Replan pending checks on contracts through v8 after upgrading. On v2–v5,
  bare `jig check` selects the default read-only checks.
- Removed custom hints for retired check commands.
- Removed `jig loop`, including scheduled Codex tasks and PR repair. Before
  upgrading, disable external dispatch jobs, inspect occurrences and retained
  worktrees with the previous runtime, and remove `[loop]` and its subtables
  from `.jig.toml`.
- Removed the repository dashboard (`jig ui`, including `--json`) and aggregate
  `jig status` (including `--tui` and `--json`). Use `jig state summary` to
  find recent run IDs, `jig status run RUN_ID --json` to inspect a failed check.

- Removed `jig info inputs`, its `freshness` alias, and its patch generator.
  Use `jig info targets --projection agent-v1 --json` to inspect existing declarations.

### Fixed

- On Linux, check targets, configured command tools, and the Git, toolchain,
  and doctor probes that Jig supervises are now killed when Jig itself is
  killed, for example by a test timeout, instead of continuing in the
  background. This covers the command Jig started directly, not processes it
  started in turn. Commands run by `jig vault run` and `jig vault exec`, and
  services started by `jig dev`, are not covered and still outlive a killed
  Jig. Linux clears this protection when the command executes a set-user-ID,
  set-group-ID, or file-capability binary, or changes its effective or
  filesystem user or group IDs.

## v0.9.4 - 2026-12-03

### Fixed

- On macOS, `jig claude launch` and `jig claude homes --usage` can use a
  home's saved `.credentials.json` when the Keychain is inaccessible. This
  lets Jig recognize signed-in homes over SSH when the login Keychain is locked.
- Generated coverage checks reject missing, incomplete, and invalid reports
  instead of manufacturing empty results or accepting nonnumeric percentages.
  Astro apps configured with a zero threshold explicitly skip coverage and
  report that exemption; other apps require a report even at zero.
- State diagnostics honor the selected Git executable, ignore ambient Git
  repository/index redirection, and bound child-process time and output.
- File-budget failure codes use typed causes rather than error-message text.

### Changed

- Adoption writes only `.agent/.cache/adopt/adopt-last.json`. The deprecated
  `.agent/state/adopt-last.json` compatibility copy and legacy receipt fields
  are retired after their migration window. Existing legacy files are left
  untouched; automation must use the canonical cache path.
- Source-repository budgets now cover shell, Python, JavaScript, and script
  templates. Existing debt may stay flat or shrink; new oversized files and
  growth fail the check. Audited source-identity and file-budget modules use
  explicit imports, and obsolete staging suppressions and the retired source
  coverage helper are removed.

## v0.9.3 - 2026-11-16

### Added

- `jig claude resume SESSION_ID` finds the Claude home that holds a session and
  launches `claude --resume SESSION_ID` there, as `jig codex resume` does for
  Codex. Jig looks for the session's transcript under each discovered home's
  `projects` directory and keeps the working directory, so Claude resolves the
  project as usual. A session in `~/.claude` keeps the native default
  configuration unless `CLAUDE_CONFIG_DIR` currently selects that directory. A
  session found in several homes, or a single match while another home could
  not be read, requires `--home HOME`, which also skips the lookup. Arguments
  after `--` follow the session ID, and `--dry-run --json` reports
  `command: "claude resume"`.

### Changed

- Upgrade the development toolchain to Rust 1.100.0 and raise the minimum Rust
  version for Jig and generated Rust library and CLI projects to 1.100.

### Fixed

- Commands that run Git or other tools through Jig, such as
  `jig file-budget`, no longer fail intermittently on busy Linux hosts with
  "the process tree could not be cleaned up safely". After each command, Jig
  confirms that no process from its process group survives. That check read
  every `/proc/<pid>/stat` file and the clock once per process, so on a host
  with thousands of processes and a slow clock source it used most of its
  500 ms budget. The check now reads a stat file only for a process that may
  be in the group and reads the clock once per 64 processes. On a host with
  7,700 processes, each command spends about 60 ms instead of about 370 ms.
  The budget is now 2 s so a heavily loaded host still finishes in time. When
  cleanup does fail, the error now includes the cause.
- `jig check migration-immutability` no longer reports Markdown files in the
  migration directory, such as an `AGENTS.md` guide or a README. Updating the
  guidance next to migrations failed the check as if a migration had changed.
  Changed, deleted, and renamed migrations are still reported, including a
  migration renamed to Markdown. When either compared revision has a symlink in
  the migration directory, Markdown there is checked like a migration, because
  a migration can load it through the link.

## v0.9.1 - 2026-10-15

### Added

- Extend the reset-aware fleet quota forecast to the `jig claude launch`
  picker. The same panel, explanation, and controls as Codex pool the
  five-hour and weekly windows of Claude's subscription bucket across
  distinct accounts; Sonnet, Opus, and model-scoped allowances stay
  per-account. Claude usage inspection now reports the login's rate-limit
  tier as the subscription bucket's `capacity_tier`, including in
  `claude homes --usage --json`. Max tiers of different sizes are refused as
  mixed capacities, and a login that does not record its tier is excluded as
  unknown capacity instead of treated as equal. A subscription window the
  usage endpoint reports with zero utilization and a null reset is marked
  `"started": false`, so an idle account still contributes its full
  allowance; this follows observed, undocumented endpoint behavior.

### Changed

- The fleet forecast is provider-neutral. It pools the bucket each provider
  names, lets a provider's stated quota tier decide capacity, and counts a
  window its provider reports as not started as a full allowance whose period
  begins at first use; any other missing or unreadable reset still excludes
  the account. The explanation states that only the primary subscription
  bucket is modeled, and mentions banked resets only for accounts that
  report them.

### Fixed

- `jig claude launch --auto` and `jig claude homes --usage` read Claude logins
  stored in the macOS Keychain. They read through Apple's `/usr/bin/security`
  tool, as the picker does, so `--auto` no longer finds every home ineligible.
  A read that waits on a permission dialog, which may appear briefly, is
  abandoned after two seconds, and that home names the picker as the place to
  allow access.

## v0.9.0 - 2026-10-14

### Added

- Add a reset-aware collective quota forecast to the `jig codex launch`
  picker. A panel above the home list shows pooled quota meters, usable account
  counts, coverage, modeled gap risk, and scheduled capacity return across every
  discovered Codex account pool. Solid meters show used quota; shaded extensions
  show window-average consumption per complete window. The panel explains the
  window-average pace, matching-plan capacity assumption, allocation scenario,
  and periodic reset model; banked resets are excluded. Unknown identities,
  capacities, or window timing stay excluded or unsupported, duplicate homes
  share one quota pool, and tied conflicting samples withhold that pool.
  Sample alignment and simulation both require quota in every account window.
  Observed blocking remains visible even at zero elapsed window time. F1,
  `?` outside search, or a panel click opens the full scrollable explanation.
  Live inspection and `r` refresh update the cached forecast. The current
  layout, 46×12 minimum, and `NO_COLOR` presentation remain supported.

- Show Codex banked reset counts in the picker's account details and
  `codex homes --usage`, including JSON. Missing counts remain unknown.
  Automatic selection favors more banked resets when current headroom ties;
  dry runs report the counts. Resets do not make exhausted accounts eligible.

- `jig codex launch --auto` and `jig claude launch --auto` select a home without
  a picker or credential prompts, using the most constrained remaining quota
  across reported windows. Automatic dry runs explain the decision in JSON;
  unknown or exhausted usage never becomes available capacity. Claude usage
  reports now include model-scoped weekly limits such as Fable.
  Known utilization remains selectable when no reset time is supplied; malformed
  windows stay ineligible while valid neighboring Claude usage remains visible.
- `jig update --add-openapi-check` gives a repository scaffolded with API
  contracts before this release the `api:openapi` check of its committed
  OpenAPI documents. Until its owner asks, each update says how.

### Fixed

- Automatic agent selection accepts known utilization when a quota window omits
  its duration, as permitted by the Codex protocol. Supplied reset times still
  enforce expiry, and malformed duration values remain ineligible.

- Backend-only changes no longer select every frontend check under
  `scripts/jig check --affected`, with or without API contracts. Frontend
  components no longer depend on the backend component: their checks read
  their own inputs, including `openapi/**` and the generated API clients, so a
  backend change cannot change their results. A frontend whose package
  scripts compile or run backend code must declare those files as inputs.
  `jig update` removes the backend dependency from existing frontend
  components in `.jig.toml` while it is still the generated single dependency
  on the repository-root backend with inferred provenance, including under an
  adopted backend id such as `workspace`, and names each dependency it
  removes; a dependency with declared provenance is kept. Unmodified saved
  models remain eligible for generated updates. The refreshed
  `.agent/jig-contract.json` is reported as a conflict, so review it and
  accept it with `--force`.
- Frontend `typecheck` and `build` checks no longer depend on the contract
  checks. Those checks produce nothing a frontend check reads, so a
  frontend-only change, or `scripts/jig check web:typecheck`, no longer runs
  `repo:frontend-contract-drift`, which builds the backend. Each contract
  check runs when its own inputs change. `jig update` removes exactly these
  generated dependencies, `typecheck` on both contract checks and `build` on
  the boundary check, and names each one; any other dependency, or one with
  declared provenance, is kept.
- Re-adoption with a capability change keeps a generated target whose owner
  declared any of its fields, such as its inputs or dependencies, and a
  contract check whose inputs the owner changed, and leaves a saved
  `openapi` document check of the backend as it is. It regenerated them as
  generation writes them, so a check could run before a target that it was
  declared to follow, or miss a change to an input its owner had added.
- In repositories scaffolded with API contracts, a new `api:openapi` check
  owns OpenAPI document freshness and `repo:frontend-contract-drift` owns
  client freshness. `api:openapi` runs only the scaffold's committed-document
  tests, each in the package that holds it, uncached and without changing the
  lockfile or checksum files (`cargo test --locked -p <repo>-http
  committed_public_openapi_is_current`, and the admin test in
  `<repo>-admin-http` when that crate or `openapi/admin.json` exists, or
  `GOWORK=off go test -mod=readonly -count=1 -run '^TestOpenAPIIsCurrent$'`,
  because Go replays a cached pass when only a document outside the module
  changed and records workspace checksums even in read-only mode), and fails
  unless each passed, so customizing or caching the general backend tests,
  renaming a document test, deleting the admin document, or another crate's
  test of the same name cannot skip them. It reads the backend test inputs
  and `openapi/**`, and belongs to the default profile. The generated Rust and
  Go workflows run every read-only `openapi` check of a component in their
  language, whatever adoption or its owner named the component. The Go check
  builds the backend module outside any `go.work` workspace, as releases do,
  so its `go.mod` and `go.sum` must resolve every dependency; a backend that
  needs workspace modules sets `api_openapi_command`, which updates keep like
  the other backend commands, and a failing check says so when a workspace
  would have applied. The drift check reads only the documents, the generated
  clients, and the JavaScript toolchain, so backend changes no longer select
  it. Newly scaffolded repositories also run it without exporting from the
  backend: it regenerates the clients from the committed documents and
  compares them. An existing `scripts/contracts.mjs` belongs to its repository
  and keeps its behavior, so a repository upgraded from an earlier version
  keeps a drift check that reads the backend, whose own script still exports
  from it; the drift check's description records which kind it is. A
  repository generated before this release gains `api:openapi` only when its
  owner asks, with `jig update --add-openapi-check`, because the check runs
  the scaffold's document tests by name and those belong to the application;
  the check then runs `api_openapi_command` if the owner set one. Until then
  its drift check keeps exporting the documents from the backend, and each
  update says how to add the check. A check its owner then removes stays
  removed, re-adoption included, and a custom repository model keeps its
  targets.
- `repo:frontend-public-boundary` is generated only where it can guard an
  admin API: for a Rust scaffold with an admin frontend, and in a Rust
  repository whose saved model already declares it, because the admin API
  can outlive its admin app. Go scaffolds, which cannot have an admin API,
  and new Rust scaffolds without an admin frontend no longer get it. The
  check now reads the Cargo manifests and lockfiles instead of every backend
  source, and package manifests instead of every file in a frontend
  workspace, and a newly scaffolded `scripts/contracts.mjs` no longer scans
  `dist/` and `target/` before the build, which only saw whatever an earlier
  build left behind; the artifact checks that run right after a build still
  scan its output. Repositories count as scaffolded with contracts when the
  drift check exists, so the generated frontend workflow keeps its
  `client-check` step without a boundary check. `jig update` narrows the
  inputs of a generated boundary check, removes an unmodified Go one with its
  profile entry and command unless another target depends on it, and names
  each contract check it removes; re-adoption retires a Go one only as an
  update does. A boundary check that its owner removes stays removed,
  re-adoption included.
- The generated `webapp-checks.yml` triggers on the files its job reads
  instead of a Go backend's paths. A Go repository's workflow no longer runs
  on Go source changes, or on every change when the backend sits at the
  repository root; its job never runs Go. Every workflow now also runs when
  the shared ESLint config or `scripts/web-node.cjs` changes, and, with API
  contracts, when `docs/public/**`, `public-docs/**`, the Go backend's
  `go.mod`, or the Rust public API and HTTP crate manifests change, which
  `client-check` scans. A frontend app at the repository root now triggers
  the workflow on any change; its filter was `./**`, which matched nothing.
  `jig update` reports the refreshed workflow as a conflict.
- `scripts/jig init` accepts `--metrics` and `--jobs`. The generated launcher
  rejected both because it could not find the destination past them.

## v0.8.0 - 2026-10-09

### Added

- Use the mouse in the `claude launch` and `codex launch` home pickers: click
  a home to select it, double-click to launch it, and scroll the homes or the
  details with the wheel. Mouse capture is restored with the terminal on
  every exit.
- Press `r` in the `claude launch` and `codex launch` home pickers to inspect
  every home again without reopening the picker. Each home keeps its previous
  sample, marked with a spinner, until the new one arrives; refresh is
  offered once the current inspection has finished.
- Add vault format 3. `vault init`, and vault setup in `jig init` and
  `jig adopt --write`, now create format 3 vaults; existing vaults are never
  migrated implicitly. `vault migrate --to 3` upgrades a format 1 or 2 vault
  atomically, keeping its identity, values, field kinds, timestamps, and audit
  history; `--to 2` still upgrades format 1, the current format is a verified
  no-op, and downgrades are refused. The Vault TUI's `m` migrates to format 3.
- Rotate the data-encryption key on a format 3 passphrase change, in the CLI
  and the TUI: all state is resealed under a fresh key, so a key recovered from
  an earlier copy cannot decrypt later state. Rotation is not revocation:
  earlier vault files and backups remain decryptable with the passphrase they
  were made with, the audit key stays the same, and previously revealed values
  may still need rotating at their source. Format 2 keeps rewrapping its
  unchanged key.
- Detect vault rollback. For each format 3 vault, a per-user rollback witness
  in `~/.jig/vault-witness`, outside every vault home, records the committed
  generation, a digest of the exact encrypted vault file, and the audit event
  that committed it. Authenticated commands refuse an older copy, a different
  copy at the same generation, and an older-format copy of a witnessed vault.
  The witness is local, not a remote authority: whole-profile rollback,
  deleting or replacing the witness, same-user or root compromise, events
  forged with a compromised audit key, and truncation of audit-only events
  after the last state change remain outside the guarantee. Never delete the
  witness to get past an error.
- Finish interrupted format 3 changes. Init, field edits, imports, migration
  to format 3, passphrase changes, and witnessed restores record a transaction
  in the witness before touching the vault, and the next authenticated command
  finishes an interrupted one instead of rolling it back. `vault status`
  reports `pending_transaction` while one is recorded; a pending passphrase
  change finishes only with the new passphrase, and an interrupted restore
  finishes when the same backup is restored again or the restored home is
  unlocked with the backup's passphrase.
- Fence other copies on restore. Restoring a format 3 backup, or a format 2
  backup of a vault already witnessed as format 3, reseals it as format 3
  under a fresh key at a generation above both the backup and the witness, so
  every other copy of that vault is refused afterwards. The result reports
  `source_format_version`, `generation`, and `other_copies_stale`, and the CLI
  and TUI say that other copies are stale. The restored vault opens with the
  passphrase the backup was created with. A format 2 backup of an unwitnessed
  vault restores as before.
- Report the vault format. `vault status` adds `format_version`, `info` adds
  `capabilities.vault_format_version`, and doctor's vault check shows it. The
  value is read from the unauthenticated public header without a passphrase
  or any write: discovery metadata, never proof of integrity, freshness, or
  rollback safety.
- Add `jig init` service options for `rust-react`: `--metrics otlp` compiles
  Batter's bounded OTLP/HTTP exporter for the foundation metrics catalog,
  enabled at runtime by `METRICS_OTLP_ENDPOINT`, and `--jobs runledger`
  (PostgreSQL only) adds a `crates/<repo>-jobs` crate whose Runledger worker
  Batter supervises inside the public API process. Both default to `none`; the
  interactive wizard offers them while it guides the project shape, and the
  init report records `metrics` and `jobs`.
- Claude usage inspection now names each home's signed-in account. The
  `claude launch` picker and `claude homes --usage` show the email Claude
  records in the home's `.claude.json` (`~/.claude.json` for the native
  default) instead of a bare "Claude"; the file holds no credentials, and a
  missing or unreadable one leaves the account unknown.

### Changed

- Redesign the `claude launch` and `codex launch` home pickers. Each usage
  window now has a meter: the fill is the quota used, a fainter continuation
  shows where the sampled pace ends up at reset, and a tick marks how far
  into the window the sample was taken. Rows carry `◆` for the best pace and
  `●` for the current home, panels are rounded and titled in their borders,
  and key hints are keycap chips. Truecolor terminals get green-to-red
  gradients, 256-color and 16-color terminals the nearest colors, and
  `NO_COLOR` keeps the glyphs and text without color.
- The `claude launch` and `codex launch` home pickers choose their layout from
  one set of breakpoints. The list sits above the details, sized to its rows
  instead of a fixed 58%, whenever that leaves the details room to show a
  home without scrolling, so tall terminals no longer split into two narrow
  columns. Shorter terminals sit the panes side by side from 120 columns,
  with the details at a readable 56–72 columns and the rest going to the
  list, and terminals too short for both show one pane at a time, with Tab
  switching between them.
- Rename the internal home-picker crate `jig-codex-tui` to `jig-agents-tui`,
  since it serves Claude as well as Codex, and drop its unused Codex-only
  entry points. Only `jig-sh` depended on it; `jig-codex-tui` stays on
  crates.io at v0.7.2 and receives no further releases.
- The home pickers size list columns to their content, so remaining quota is
  no longer cut off, and show it as one compact label per home (`5h 58% ·
  weekly 82% left`). The projection always names its window. The details
  pane lists account and usage before the home's path and configuration,
  drops the window duration its label already names, and indents wrapped
  lines under their value. The focused pane has an accent border, the
  footer drops its least important key hints first on narrow terminals, and
  the Claude picker no longer says "Codex" when no projection can be ranked.
- Rename `info freshness` to `info inputs`; `freshness` remains a hidden alias.
  The report's `command` field is now `info inputs`. The command previews
  action input declarations, and Jig has recorded no target freshness since
  `jig work` was removed. `docs/target-freshness-integration.md` moves to
  `docs/action-input-declarations.md`.
- When invoked from the repository root, `info --commands` next steps use
  `scripts/jig ...` and `adopt .` instead of embedding absolute launcher and
  repository paths. From any other directory they stay anchored to the
  discovered root, and the report's `root` field always carries the absolute
  path.
- Retire leftover work-era wording: the `info` help no longer mentions gates,
  and the generated `AGENTS.md` no longer says `file-budget audit` creates no
  receipts.
- **Breaking:** authenticated vault operations now require a writable per-user
  `~/.jig/vault-witness`, including operations on format 1 and 2 vaults selected
  with `--home` or `JIG_VAULT_HOME`. Shared witness locks serialize legacy
  operations with migration of another copy of the same vault. A writable
  vault home alone is no longer sufficient when the user profile is read-only;
  `vault status` remains a read-only, non-creating probe.
- **Breaking:** Jig 0.7.2 and earlier cannot read format 3 vaults or their
  backups. Before migrating a vault or creating a new one, make sure every Jig
  runtime that uses it, including one selected by a repository's runtime pin,
  supports format 3. Keep an encrypted backup and a format-3-capable binary
  until recovery is verified; copying old files or deleting the witness is not
  a supported recovery.
- **Breaking:** a newly chosen vault passphrase, at `vault init`, vault setup
  in `jig init` and `jig adopt --write`, the TUI, or `vault passphrase change`,
  must be at least 16 UTF-8 bytes and estimated by the pinned zxcvbn 3.1.1
  estimator to need at least 2^40 guesses, replacing the 12-byte floor.
  Rejections never reveal the candidate or its estimate. The estimate is
  guesswork, not a measured entropy guarantee: it considers only the first 100
  characters, and it scores dates against the current UTC year, so a
  date-bearing passphrase near the threshold can be judged differently in a
  later year. Existing passphrases are never revalidated; unlock, migration,
  backup, and restore keep working.
- Once a restore has recorded its transaction, its encrypted staging directory
  (`.jig-vault-restore-*.tmp` beside the target) is never deleted
  automatically. An abandoned restore leaves it for the operator to inspect
  and remove; a new restore uses fresh staging.
- Generated agent guidance adds a managed Vault rule: never delete, move, or
  edit the vault rollback witness or its journals, and report rollback, fork,
  and pending-transaction errors to the operator. `jig update` refreshes the
  rule in existing repositories.
- New `rust-react` applications pin Batter `18cdf97` and use its canonical
  service path: sealed `HttpBoundary` assembly with OpenAPI routes admitted
  through derived route inventories, `AdmittedRequest` handlers, rendered probes
  that keep the documented contract, readiness conditions, checked completion
  through `batter::service::start`, and redacted `batter::settings`
  configuration. PostgreSQL applications add a supervised database health
  monitor, so readiness follows connectivity and recovers without a restart,
  migrations on a retired-on-failure lease, and per-test template databases
  from Batter's SQLx fixture harness through `scripts/test-postgres.sh`, which
  replaces `TEST_DATABASE_URL` with `POSTGRES_TEST_ADMIN_URL`. The admin
  surface sends private-response headers on every response and checks
  same-origin Fetch Metadata and an `x-admin-request` marker on mutations.
  Generated `TestApp` construction is now async. Existing application source
  is not migrated by `jig update`.

### Fixed

- Generated Runledger applications retain SQLx's missing-migration guard for
  application history, rejecting a deployed bundle that omits an applied
  application migration while accepting the bundled Runledger history.
- Reject `rust-react` repository names whose generated packages would collide
  with Batter-owned packages that the selected shape adds, such as
  `runledger-core` for a repository named `runledger` with `--jobs runledger`.
- Rendered files keep the trailing newline their templates end with. Earlier
  renders dropped it, so generated launchers, workflows, and manifests were
  incomplete text files and the source checkout's launcher parity check
  failed after every re-render.
- The guides seeded into the agent map during `init`, `adopt`, and `update`
  now come from the same Git-aware listing as `agent-map generate`, so
  Git-ignored guides no longer appear in `agent-map.md` after an update.
  Guide discovery for `check agent-guides` and the agent map no longer
  descends into nested repositories, whose guides belong to them; Git ignore
  rules still do not exclude existing guides.
- Preserve operator guidance when an output or process failure also encounters
  an audit integrity refusal, and keep malformed journal contents out of errors.
- Let CLI and bootstrap initialization finish a recorded init even if today's
  strength estimate rejects its authenticated credential; fresh credentials
  still require the current policy.
- Route integrity failures, including missing or mismatched recovery journals
  and missing audit logs, to the operator with instructions to preserve recovery
  data instead of editing the witness or its journals.
- Serialize legacy vault restore installation with same-ID migration. If
  migration wins before or after restore finalization, leave the target absent and
  request a retry through witnessed recovery.
- Report uncertain pending-marker publication with recovery guidance, including
  retaining both passphrases after an interrupted credential change.
- Retry complete output alias scans after transient witness entry disappearance,
  while retaining fail-closed checks and a bounded retry limit.
- Remove the lifetime witness entry-count cliff from authenticated vault
  access and existing-file output checks. Scans still validate complete
  authority, retain bounded state, and preserve witness history; their
  filesystem work remains proportional to retained entries.

- Reject an audit append that would exceed the log's read limit before any
  audit write or pending transaction, keeping the existing vault usable.
- Keep initialization available in the Vault TUI after an init interrupted
  before its pending marker; an orphan journal no longer advertises recovery.
- Verify a format 3 backup's archived mutation checkpoint before restore
  replaces it, refusing missing anchors and mismatched generations without
  advancing the witness or installing the target.
- Allow initialization on the first attempt after a restore interrupted
  before its pending marker, while preserving abandoned staging.
- Explain independent-profile witness divergence and operator backup/restore
  recovery; newer-state and fork refusals now include recovery guidance.
- Explain operator recovery on rollback and older-format replay refusals,
  including using the current or restored home without editing the witness.
- On macOS, the Claude home picker's usage check no longer prompts for
  Keychain access as `jig`. It reads with system dialogs disabled, then
  requests permission through Apple's `/usr/bin/security` tool, whose
  "Always Allow" approval survives Jig rebuilds and upgrades.
- `jig check contract` with any `--comparison-*` option runs with repository
  scope in the runtime, as the generated launcher already expects.
- `jig init` with options but no path now also prints the missing-path hint,
  and usage hints no longer depend on the executable being named `jig`.

## v0.7.2 - 2026-10-05

### Fixed
- Allow broad semicolon-separated SQLx inventory sources
- Support backup restore on macOS
- Keep macOS ACLs from bypassing restore privacy
- Refuse restore parents whose ACL allows delete
- Classify external cfg(test) module descendants as test code
- Follow Rust's module directory rules when resolving mod declarations
- Treat manifest-configured Cargo targets as production roots
- Derive Cargo target roots from manifests instead of filenames
- Recognize a Cargo target named main.rs in a target directory
- Honor Cargo auto-discovery settings for target roots
- Match Cargo's own rules for default and discovered targets
- Retract guessed module directories and overridden target names
- Settle the root set and consider every enclosing package
- Keep a test filename from reclassifying what the file declares
- Classify each loading of a file, and decline when roots never settle
- Protect only the loading Cargo compiles
- Require a trusted path for every restore ancestor
- Refuse ownership-ignoring volumes anywhere on the restore path
- See production declarations in blocks and outside the crate roots
- Read a raw path attribute as the path attribute
- Clear inherited macOS ACLs from vault homes and private outputs

### Changed
- Record SQLx external cfg(test) module task
- Close jig-sh-sqlx-external-test-modules-uq7j
- Record jig-sh-3mwh macOS vault ACL follow-up
- Share the macOS ACL module across the crate
- Close jig-sh-3mwh

### Tests
- Cover every refused restore parent ACL permission
- Cover preflight through an ancestor owned by another user

### Other
- Begin v0.7.2-dev development

## v0.7.1 - 2026-10-04

### Added
- Distribute verified Jig release binaries
- Add standalone binary installer

### Fixed
- Make passphrase errors safe for agents
- Accept jig:// references in vault run mappings
- Keep operator-only vault setup out of next steps
- Withhold the vault passphrase from non-vault commands
- Share the main checkout's vault with linked git worktrees
- Explain unsupported harness stubs when repo context fails
- Route --home and vault-directory recovery to the operator
- Offer withheld-passphrase wrapping only for check and run
- Forbid wrapping Jig runners in vault exec or vault run
- Keep existing worktree-local vaults instead of failing closed
- Never let worktree-local guidance block a kept vault
- Require SQLx-specific evidence before enabling SQLx
- Honor implied SQLx when filling migration defaults
- Require established ownership for SQLx migration dirs
- Treat unowned migration dirs as ambiguous for SQLx
- Keep competing SQLx migration owners ambiguous
- Show install guidance when an older Jig shadows the binary

### Changed
- Move Git helpers into policy/git.rs
- Share the no-follow Git pointer reader across runtime
- Record vault guidance review validation
- Record branch validation runs
- Run vault-named doctor tests when doctor sources change
- Record vault review-fix validation runs
- Record final branch validation runs
- Record guidance fix validation runs
- Record worktree-local vault validation runs
- Trial Ubicloud for the Linux test suite
- Move all Linux workflows to Ubicloud
- Fix proxy shutdown and reuse release and fixture work
- Reject release reuse when Git status cannot be read
- Isolate fresh Cargo home builds from the fixture cache
- Consolidate validation jobs and reduce fixture optimization
- Reuse the built Jig binary across fixture checks
- Reuse test builds and streamline frontend and policy checks
- Right-size short jobs and focus minimal-feature PR tests
- Include test orchestration in affected-check inputs
- Retain optimizations on GitHub-hosted runners
- Claim jig-sh-so4.2
- Record SQLx evidence validation runs
- Record SQLx evidence repair validation runs
- Close jig-sh-so4.2
- Record SQLx ownership fix validation runs
- Record unowned migration fix validation runs
- Record SQLx owner ambiguity fix validation runs
- Retain binary distribution validation records
- Record jig-sh-so4.2 follow-up fixes and decisions

### Documentation
- Reflow vault exec help after jig:// wording
- Say a null vault_main_checkout_root does not rule out a worktree
- Add operator-owned vault guidance to generated repos
- Mark linked-worktree vault sharing as a compatibility break
- State that passphrase withholding is process hygiene

### Tests
- Prove policy Git helpers withhold the passphrase from Git
- Assert the human summary names the shared main checkout

### Other
- Begin v0.7.1-dev development
- Rustfmt the operator-only doctor assertion
- Repair round 1: Recommended outer vault wrapper can persist concealed values in run history
- Repair round 1: Unproved requirement: distribution
- Repair round 2: Unproved requirement: distribution
- Keep Jig run history local and untracked
- Diagnose tracked run journals in downstream repositories
- Repair round 1: Include other-clone history preservation in migration guidance
- Repair round 2: Include other-clone history preservation in migration guidance
- Preserve ignored run history during release development bump

## v0.7.0 - 2026-10-03

### Added

- Add `jig loop show <occurrence>` (and `--json`) to report one loop
  occurrence and the evidence its tick recorded: what the workflow observed and
  did, each action and worker run with bounded output, and errors. It also
  names the worker receipt of an occurrence recorded by an earlier runtime.
- Add `[repository] tracker = "beads"` for contract version 9. It declares that
  the root `.beads/` directory holds issue-tracker state rather than source, so
  tracker updates stay out of repository source identity and do not make a
  planned run stale. It replaces `[work] receipt_metadata = ["beads"]`, which
  earlier contracts keep using.

### Changed

- Keep generated root agent guidance focused on repository policy and link to
  backend ownership guides and workflow references. Contract 9's
  `jig check agent-guides` validates local Markdown links in existing guides,
  including ignored files and explicitly configured component guidance. Missing
  optional guides need no placeholders, and heading organization is advisory.
  Contracts 2 through 8 retain their earlier guide-validation policy.
- **Breaking:** `jig check agent-map` validates CommonMark references and safe
  repository paths in every supported contract version. Maps with unescaped
  literal percent signs, undefined references, or symlinked targets can now fail.
  Preserve authored content before regenerating a generated map with
  `jig agent-map generate`; correct custom maps directly.
- **Breaking:** generated repositories move to contract version 9, consolidating
  the unreleased epochs 9 through 12 into one successor to the v8 contract
  generated by the latest stable release, 0.6.0. This runtime still runs
  repositories on contracts 2 through 8.
  Contract 9 has no `[work]` section. `.jig.toml` rejects it, the template no
  longer renders the `verify` evidence gate that repeated
  `repository.default_check_profile`, and `jig info` omits `check_tools`,
  `work_gates`, and their human-readable lines. `jig update` and `jig adopt` move
  `[work] receipt_metadata = ["beads"]` to `[repository] tracker = "beads"`,
  drop the rest of `[work]`, and report any project-authored gates, checks,
  tracker, or other settings they dropped in `warnings` (update) or `notes`
  (adopt). Repositories on contracts 2 through 8 still load `[work]`. Their
  execution-authority digests stay unchanged unless `iteration_profile` was
  set or `refinements` was nonempty; those retired values no longer enter
  execution authority. Runtimes 0.6.0 and earlier reject
  contract 9, so move a `.jig/runtime-version` pin to a release that supports it
  before updating a pinned repository. `jig doctor`'s optional contract
  migration check now describes the move to the current contract.
- Rust adoption detects direct `sqlx::migrate!` invocations through the Rust AST,
  including comment-separated paths, without treating strings or comments as
  code. This is bounded syntax coverage: large valid sources can be skipped
  with a warning. Non-candidate files skip parsing; a token-complexity budget and fixed
  parser stack prevent deeply nested or long recursive syntax from aborting
  adoption. Unparseable or over-budget sources produce warnings; macro expansion
  and name resolution remain outside this adoption signal.
- Dev-proxy workspace discovery parses `pnpm-workspace.yaml` with a YAML parser,
  supporting multiline flow lists, escaped strings, and aliases. Malformed YAML
  and non-string package entries now fail explicitly. Empty documents and
  absent/null package lists yield no patterns; glob and filesystem restrictions
  remain unchanged.
- The native SQLx unchecked-call check and TODO inventory now use a Rust AST
  parser, detecting direct calls separated by comments or newlines and accepting
  complete `include!` expression fragments. Root-level `tests/` paths are now
  classified as test code, so production counts can decrease on upgrade.
  Unreadable or unparseable sources now fail both commands and preserve the
  existing TODO; parse errors include both file and expression parser locations.
  Missing worktree paths still listed by Git are skipped. This remains a bounded
  source inventory, not complete Rust syntax coverage or compiler analysis:
  macro input is inspected only for recognized expression macros, and aliases,
  arbitrary cfg expressions, and external module/include relationships are not
  resolved. Lexical matches in opaque macro bodies and function-value references
  that the old scanner counted may disappear; newly detected calls can make
  previously passing checks fail. Review regenerated inventories when upgrading.
- Automatic Rust focus now compares against the merge base with the default
  branch, like native checks, instead of a work-plan baseline, and falls back to
  the whole workspace when that base cannot be resolved.
- A target that does not succeed now records `output_tail` in its run result:
  the final 4,000 bytes of its stdout and stderr, cut at a character boundary,
  with counts of any omitted earlier bytes.
- `jig update` retires the legacy file-budget checker by evaluating
  `repo:file-budget` itself, then evaluating again just before deleting the
  checker, instead of requiring an earlier passing receipt.
- Manual `jig loop tick` occurrences now stay in loop history after they finish,
  like scheduled ones, instead of being removed when they need no attention, so
  `jig loop status` lists them and their evidence remains available.

### Fixed

- Preserve project-authored checks, work gates, and legacy Beads tracker settings
  when adopting a pinned template on contract 2 through 8. Reconcile generated
  check catalogs without discarding authored actions, and resolve exact action
  identities before compatibility aliases.
- The dashboard Timeline failure filter excludes cancelled and skipped targets,
  matching the Health view. Truncated run output reports an unknown omitted
  character count when only an upstream byte count is available; complete output
  retains exact Unicode character counts.
- Manual loop occurrences with retained worktrees require attention when their
  evidence cannot be durably recorded, preserving the publication-failure signal.

### Removed

- **Breaking:** remove the MCP stdio server, `jig mcp`, every MCP tool, and the
  `mcp` runtime/install profile in all contract epochs. Agents use the CLI with
  `--json` for inspection, plan previews, execution, and run status. The current
  contract remains v9. `jig mcp` is an unknown command that exits
  with status 2. Generated repositories no longer receive
  `.mcp.json`, contract checks do not require it, and `jig info` omits MCP command
  discovery fields. Update and re-adoption with `--force` retire a previously
  managed exact Jig registration, preserving other servers and settings and
  releasing file ownership. Unmanaged, customized, malformed, and nonregular
  config remains untouched. MCP-only public `jig-contract` tool constants are
  removed. CLI execution, JSON projections, and run history remain available.
  This source checkout keeps an empty unmanaged `.mcp.json` only for the
  released 0.5.0 harness until its runtime pin can advance.
- Stop shipping ExecPlan and structured-work guidance. Generated repositories no
  longer receive `.agent/PLANS.md` or `.agent/plans/.gitkeep`, generated `AGENTS.md`
  no longer directs agents to ExecPlans or `jig work`, and the default Codex skills
  omit `jig-exec-plans@jig-skills`. `jig update` reports both formerly managed files
  as removed paths and deletes them with `--force`; move any local edits to
  `.agent/PLANS.md` first. Existing `.jig.toml` skill lists are preserved, so remove
  `jig-exec-plans@jig-skills` there to stop expecting it.
- **Breaking:** remove the `jig work` commands and the `jig.work_*` MCP tools.
  `jig work` is an unknown command that exits with status 2, and generated
  launchers no longer list it. Work-gate evaluation and the receipt reuse it
  performed are gone, so every check executes its targets. The hidden
  `jig status --freshness-timeout-ms` option is removed, and `jig status` human
  output no longer prints a `Work:` line. `[work]` configuration still loads
  through contract version 8.
- **Breaking:** stop reading work plans, sessions, and decisions. The hidden
  `--plan-id` option and the `plan_id` argument of contract 2–5 manifest tools
  are removed in every contract version and rejected; those manifest tools now
  reject any argument they do not declare. Generated launchers no longer
  special-case `check --plan-id … contract`. Automatic Rust focus
  (`{"kind": "automatic"}`) rejects its former `plan_id` field. Runs no longer
  record a plan, and `jig status run` no longer reports
  `work_plan_id`; run history that recorded one in a prepared native input
  still loads. jig-contract drops `RustFocusV1::Automatic::plan_id` and
  `PreparedNativeInputV1::work_plan_id`.
  `jig state summary` reports run-history counts and recent target results.
  `jig status --json` uses `schema_version: 4` without its `work`
  section. `jig ui` drops the Work tab, plan detail, and session, plan, and
  decision timeline rows, starts on Timeline, and removes `--plan`; its recorder
  document uses `schema_version: 4` without `snapshot_kind`,
  `current_session_id`, `counts`, `open_plans`, or `history`. Run-history rows and
  failures carry no `plan_id` or `session_id`. `jig state archive` no
  longer retains receipts and runs for open plans, `jig state compact sessions` is
  removed, and `jig state restore` no longer accepts the sessions backups it
  created.
  Existing `sessions.jsonl`, `plans.jsonl`, and `decisions.jsonl` files stay in
  place and are still sized by `jig state diagnose`, which no longer analyzes
  session recursion. The loop `noop-status` workflow no longer reports open plans
  or work-gate counts.
- **Breaking:** stop recording check receipts and target freshness. `jig check`
  and `jig run` record their results only in run history
  (`runs.jsonl`). Directly executed manifest tools, `migration add`, and policy
  checks no longer record anything. Target identities, dependency execution
  proofs, and their validation are gone. Epoch-8 `inputs_policy` and
  `source_state` declarations are still validated and reported, and action
  `inputs` still drive `--affected`. `--no-receipt` is rejected, and check and run
  output no longer includes `receipt_id`, `reused_from`, `target_freshness`,
  `target_identity`, or
  `target_identity_error`; plan again instead of submitting a plan from an
  earlier runtime. Existing `runs.jsonl` records that carry those fields still
  load. `jig state summary` now reports `runs`, `target_results`,
  `failed_target_results`, and `recent_target_results` from run history. `jig ui`
  reads its Timeline and Health tabs from run history, and its recorder document
  uses `schema_version: 4`: `target_stats` replaces `tool_stats`, timeline
  rows are target results, failures carry `output_tail` instead of
  `stderr_preview`, the `failure_output_chars` limit replaces
  `failure_stderr_chars`, and the `state.runs` error scope replaces
  `state.receipts`. The contract version is unchanged.
- **Breaking:** stop writing loop receipts. Each loop occurrence's tick instead
  records one evidence document under `<git-dir>/jig/loop/evidence/` (the
  ignored `.agent/runtime/loop/evidence/` without Git metadata), outside the
  checkout, kept while the occurrence stays in loop history and reported by
  `jig loop show`. Recording that evidence replaces receipt publication as the
  tick's commit point: if the write fails, a manual occurrence or an otherwise
  successful scheduled one requires attention.
  Nothing writes `.agent/state/receipts.jsonl` any more. `loop tick` returns `occurrence_id` instead of
  `receipt_id`, and `loop dispatch`, `loop clear-attempt`, and
  `loop acknowledge-occurrence` no longer return `receipt_id`; clear-attempt and
  acknowledgement are plain state changes that record no evidence. Worker runs
  appear in their action as a `worker` object instead of `worker_receipt_id`,
  and scheduled occurrences carry `worker_invoked` instead of
  `worker_receipt_id`, so `jig status --json` and the `jig ui` recorder move to
  `schema_version: 4`. Existing `schedule.json` records with `worker_receipt_id`
  still load. Repo-mode Codex tasks no longer verify receipt-journal appends,
  so the 64 MiB journal limit and the `receipt_append_valid`,
  `receipt_ambiguity`, and `journal_unverifiable` diagnostics are gone; a worker
  must leave the shared checkout clean. The contract version is unchanged.
- **Breaking:** stop reading the receipt journal. `jig state export receipts`
  and `jig state diagnose --deep` are removed and rejected as usage errors, along
  with receipt payload analysis and the receipt-to-run linkage report.
  `jig state diagnose` JSON drops `deep`, `receipts`, `run_linkage`, the
  `integrity.run_linkage` and `integrity.run_linkage_findings` fields, the
  per-stream `deep_analysis_*` fields, and the `archive_receipts` and
  `export_receipts_before_repair` recommendations. It now recommends
  `archive_runs` whenever `runs.jsonl` reaches 8 MiB, and a new
  `legacy_state_streams` recommendation reports the bytes left in
  `receipts.jsonl`, `sessions.jsonl`, `plans.jsonl`, and `decisions.jsonl`.
  `jig state archive --before` now archives completed run histories by default
  and leaves `receipts.jsonl` alone; `--include-runs` is hidden and has no
  effect. Its JSON drops `source_path`, `archive_path`, `recovery_backup_path`,
  `receipt_count_before`, `receipts_archived`, `receipts_retained`,
  `uncompressed_bytes`, `compressed_bytes`, `sha256`, `content_sha256`, and
  `runs_included`, keeping the `runs_*` fields. `jig state restore` accepts only
  runs backups; receipt backups stay in `.agent/.cache/` as gzip JSONL. Repo-mode Codex tasks now treat uncommitted changes to a legacy
  `receipts.jsonl` as dirty like any other path. Existing `receipts.jsonl` files
  stay in place; keep them as history or delete them. The contract version is
  unchanged.
- Stop validating the retired `[work].iteration_profile` and `[[work.refinements]]`
  settings. Both are still accepted so existing configuration loads, never affect
  execution authority, and are dropped by `jig update`.
- **Breaking** for `jig-contract` users: remove the unused `tool` constants for
  the removed work, plan, session, and decision tools (`WORK_*`, `PLANS_*`,
  `SESSION_*`, and `DECISIONS_ADD`).

## v0.6.0 - 2026-09-27

### Added

- Support `.jig/runtime-version` release pins in generated launchers, with exact
  crates.io installation, compatible installed-binary reuse, and CI executable
  caching independent of template source revisions. Generated launchers and
  staged-render checks prevent older runtimes or templates from replacing
  pin-aware scripts during updates and re-adoption.
- Allow isolated scheduled Codex tasks to run an optional `prepare_command` in
  their new worktree before agent launch. The command runs under the configured
  Codex sandbox; failures retain the worktree and report bounded output without
  starting the agent. Existing task configurations need no changes.

### Changed

- Make structured work, receipt inspection, and ExecPlans optional in generated and
  repository guidance. Recommend checks for the affected behavior instead of a full
  backend suite for every change, and retain standalone `jig file-budget` diagnostics.
- Start ready read-only dependent checks when their own prerequisites complete,
  without waiting for unrelated checks in the same execution layer. Preserve
  resource admission, effectful execution, and fail-fast ordering constraints.
- Run inexpensive local preflight checks before the full workspace suite in this
  source repository, and reduce CI test serialization and redundant check builds.

### Fixed

- Skip unused source-runtime repair seeds in release-pinned repositories and
  suppress doctor warnings about those inactive caches.

- Include configured shared frontend workspace roots in both web workflow path filters, so changes to shared frontend code run web checks.
- Forward available `vault exec` output promptly even when a child writes no
  newline, while retaining enough trailing bytes to redact concealed values.
- Keep ready check scheduling and cancellation responsive when resource admission,
  source observation, reuse publication, or local validation cleanup is delayed.
- Explain when a receipt is stale only because Git identity changed, while still
  requiring fresh evidence before reuse.

## v0.5.0 - 2026-09-22

### Added

- Add `jig dev recover --session ID`, exact-session `jig dev stop --session ID`,
  and `jig dev status --session ID` / `--all` for inspecting and repairing dev
  sessions from a selected state directory. Normal launches can recover eligible
  interrupted sessions while preserving evidence needed for safe cleanup.
- Add native evidence gates to `jig work check`, typed focused Rust checks, and
  opt-in `agent-v1` projections for work and target inspection. Workflow errors
  now point to actionable corrections, and scheduled task attention explains
  the affected checkout and receipts.
- Pin the released runtime used by `scripts/jig` in this source checkout and add
  `scripts/jig-dev` to build and validate the current source through the launcher.

### Changed

- Generate new `rust-react` applications with Batter-protected startup and
  shutdown, lifecycle-aware HTTP admission, and finite database bootstrap.
  PostgreSQL pools are registered through Batter before probing. New application
  scaffolds support PostgreSQL or no database; SQLite is no longer a scaffold
  option. They require Rust 1.94 on Unix and pin the unpublished Batter facade
  to revision `bd836a2`. The generated HTTP wrapper supplies server-generated
  request correlation. Existing application source is not migrated by
  `jig update`; Rust library and CLI presets remain independent.
- Distinguish source builds from published releases: the workspace now carries the
  next `-dev` package version between releases, and `jig --version` adds Git commit
  distance, revision, and dirty state for builds from an unreleased checkout.
- Advance the default branch to the next patch `-dev` version after a successful
  automated release, while allowing the release workflow to promote the current
  development version to its stable counterpart.

### Fixed

- Reject Rust-react application names that would conflict with Batter packages
  before writing destination files.
- Verify shared proxy capabilities before reusing a live proxy, and preserve
  certificate scope and shared certificates when proxy readiness is uncertain.
- `jig state diagnose --deep` now detects receipts whose run history is
  unavailable. Deep diagnosis joins receipt `run_id` values and child receipts
  named by `jig.work_check_targets/v1` and `jig.work_check/v2` batch evidence to
  the active run journal, verified run archives, and manifested run backups, and
  reports each affected run with its child and batch receipt IDs, explicit
  counts, and truncation flags. Findings distinguish missing, unverifiable,
  inconsistent, and backup-recoverable history; live, completed, and verified
  archived lifecycles are never labeled orphans, and a failed or truncated scan
  reports `incomplete` instead of `clean`. Shallow mode discloses that linkage
  was not checked, `ok` reports command completion only, and the new
  `integrity` object plus human summary separate integrity findings from
  command success. Recovery guidance is read-only: export affected receipts and
  record a decision naming the affected IDs, or restore a verified exact backup
  after preserving newer appends; nothing fabricates run events.
- Run archive and restore validation now applies the runtime's complete queued
  plan-structure contract, including execution-layer coverage and dependency
  ordering. Structurally invalid hand-edited or cross-version run journals are
  rejected before archival or replacement.

## v0.4.0 - 2026-09-18

### Added

- Add `jig work retire` and the `jig.work_retire` MCP tool for explicit
  non-success retirement of an open work plan. Retirement requires a structured
  disposition (`cancelled`, `superseded`, `duplicate`, `obsolete`) and a nonblank
  reason, accepts an optional `--superseded-by` reference, evaluates no required
  gates, and records no successful gate evidence. It reuses the existing
  plan-close lease, open-state recheck, and linked-run rejection, appends an
  additive `retirement` object to the existing append-only `close` plan event and
  its state receipt, and ends a session only when the plan's open receipt proves
  that session owns the plan. `work finish` stays evidence-gated and uses the
  same ownership-safe session teardown.

- Add the 0.4.0 contract v8 epoch, combining the unreleased bounded-argument,
  literal-argv, explicit-shell, target-freshness, and working-file-authority
  changes. Bind repeatable `jig run --arg TARGET:NAME=VALUE` or MCP
  target-keyed arguments only to whole argv positions; never parse or expand
  their values. V8 rejects implicit shell fallback, defaults action input policy
  to `whole_repository` and source state to `git`, and permits audited command
  actions to opt into `exhaustive` inputs and `worktree` source authority.
  Preserve released v7 file-budget configuration and v6/v7 native
  migration-name compatibility.

- Add `jig info freshness` to inspect conservative target policies and preview a
  paired `.jig.toml` / `.agent/jig-contract.json` adoption patch. Worktree and
  exhaustive opt-ins require explicit target selection and owner assertions.
  Generated checks stay on Git freshness, including Cargo formatters.

- Reuse compatible original receipts across work plans for plan-independent v8+
  targets. Newer failed, expired, or incompatible outcomes block older passes.
  Native runners and their transitive dependents stay plan-local.

- Add `jig claude homes` and `jig claude launch` with the shared searchable
  picker, optional subscription usage, and dry-run JSON. Existing repositories
  need `scripts/jig update --recopy` so Claude launches preserve the invocation
  directory.

- Share one internal agent-provider workflow across Claude and Codex for
  preflight, inspection, picker selection, dry-run, and execution. Cursor
  support is prepared but not shipped.

### Fixed

- Keep machine-local Beads paths out of exports through the repository sync
  helper and CI guard. Continue Linux argv PATH searches past unavailable
  filesystem entries while preserving direct-executable errors.
- Include argv programs in Doctor readiness checks, restore schema-dump and
  execution runner diagnostics, and preserve macOS PATH error traversal.
- Fix `jig check --plan-id` when checks include native file-budget actions.
- Keep MCP sessions usable after malformed JSON or duplicate-key requests, with
  parse-error responses in both supported framings. Include the manifest path
  when the launcher compatibility probe rejects malformed or duplicate-key JSON.
- Preserve custom command-backed migration aliases across v8 update and recopy,
  including their existing `NAME` environment interface. Keep the new 200-byte
  native migration-name bound scoped to v8; v6/v7 retain their previous validation.
- Fix dev-app cleanup after launcher loss, including macOS races where the child
  exits during group signaling.
- Keep concurrent receipt-journal creation race-safe and bound receipt
  publication across session and journal locks.

### Changed

- Breaking: remove the `jig prompt` library CLI (`get`, `copy`, `add`, `edit`, `remove`, `list`, `search`, `export`, `import`), its user/repo/pack file registry, MiniJinja rendering, clipboard helpers, and `JIG_PROMPT_HOME` override. Named prompt packs are no longer a Jig surface. This is a runtime-owned CLI removal and does not require a new contract epoch.
- Breaking: replace the loopback browser dashboard with one unified, read-only terminal application. `jig ui` starts on Work and `jig status --tui` starts on Status; both expose Status, Work, Timeline, and Health. `jig ui --json` now emits a bounded recorder schema-1 document directly, and `jig ui --plan PLAN_ID --json` emits a bounded plan schema-1 document, ending support for browser URLs and HTTP JSON endpoints. A hidden `--port` parser returns a migration error and may be removed in a later release. Dashboard/status readers now cap each logical sessions, plans, decisions, or receipts record at 1,048,576 bytes; oversized legacy records yield partial `record_too_large` observations and can be located with `jig state diagnose` before repair or compaction. This dashboard change leaves generated launcher scope and the append-only state format unchanged and does not itself require a new contract epoch.
- Breaking: remove the external status-provider subsystem, its configuration, protocol DTOs and schemas, process execution, and Packages and Blockers dashboard views. `[status]` and `[[status.providers]]` are now rejected as unknown configuration, `jig ui --status-refresh-seconds` is rejected as an unknown option, and `jig status --json` advances to schema version 2 with only local repository, work, loop, and collection-error fields. The terminal dashboard has one completion-relative local refresh domain.
- Breaking: stop publishing the internal `jig-status-tui` crate after moving both terminal-dashboard entrypoints into `jig-ui`; previously published versions remain available but neither internal crate is a supported cross-version integration boundary.
- Make Beads integration JSONL-first. Doctor validates the bounded export without invoking `br` or opening SQLite. The work-link journal preserves historical issue snapshots and rejects corrupt, conflicting, unsupported, or torn authority before an append becomes durable.

### Documentation

- Add an end-to-end scheduled Codex task guide covering checkout selection, mutating prompt requirements, nested receipt boundaries, and cron, launchd, and systemd dispatchers.
- Clarify ExecPlan authoring and execution guidance.

## v0.3.0 - 2026-09-05

### Added
- Run codex tasks on schedule
- Harden scheduled workflow execution
- Enforce cognitive complexity defaults

### Fixed
- Harden scheduled task lifecycle
- Model checkout lifecycle invariants
- Harden scheduling policy
- Preserve scheduled completion evidence
- Make schedule state durable and resolvable
- Satisfy loop branch policy gates
- Stabilize cognitive complexity CI
- Release advisory leases explicitly
- Preserve loop evidence across stale observations
- Bind loop mutations to durable authority
- Make review follow-ups retry-safe
- Harden review follow-up boundaries
- Isolate review thread mutation budgets
- Revalidate loop effects at commit boundaries
- Refresh PR review authority before commit
- Make authority witnesses complete
- Make schedule authority cutover recoverable
- Restore loop branch CI
- Gate Linux-only test import

### Changed
- Split runtime by responsibility

### Documentation
- Improve Jig onboarding and track follow-up work
- Reconcile changelog release boundaries

### Tests
- Canonicalize macos worktree paths
- Keep path assertion within loc policy
- Isolate scaffold Clippy fixtures from Bun

### Other
- Fix loop runtime review findings
- Fix loop review boundary failures
- Fix transactional loop review findings
- Fix ambiguous loop lifecycle outcomes
- Fix loop attention and receipt boundaries
- Fix shared loop authority boundaries
- Fix loop execution authority gaps
- Fix loop review lifecycle gaps
- Fix pr manager lifecycle review findings
- Fix loop state review boundaries
- Fix loop execution evidence boundaries
- Keep cancellation regressions within rust loc limit
- Record passing loop remediation gates
- Fix loop authority ownership boundaries
- Chore record round eleven fmt evidence
- Chore record round eleven gate evidence
- Fix loop authority and preparation boundaries
- Chore record round twelve gate evidence
- Fix loop trust and mutation boundaries
- Chore record round thirteen remediation
- Chore satisfy Rust file size gate
- Chore record round thirteen gate evidence
- Fix loop review observation boundaries
- Chore record round fourteen evidence
- Fix loop worker authority boundaries
- Test enforce exclusive worker receipt append
- Fix preserve loop authority boundaries
- Chore record round sixteen gates
- Fix keep manual occurrence through receipt
- Chore record round seventeen gates
- Fix guard PR repair snapshot boundaries
- Test isolate branch lease loss
- Chore record round eighteen gates
- Fix close loop finalization boundaries
- Chore record round nineteen gates
- Fix loop authority and observation boundaries
- Chore record round twenty gates
- Harden loop mutation boundaries
- Record loop hardening gate evidence
- Harden loop renewal and stale finalization
- Record loop renewal gate evidence
- Harden receipt and PR validation boundaries
- Record receipt hardening gate evidence
- Harden loop transaction and worker boundaries
- Record loop transaction gate evidence
- Preserve loop schedule and cleanup authority
- Record schedule authority gate evidence
- Harden loop cache and PR authority
- Preserve read-only loop cache status
- Record loop cache authority gate evidence
- Protect loop coordination authority
- Record coordination authority gate evidence
- Make loop state receipts transactional
- Record transactional receipt gate evidence
- Make receipt journal locks RAII guards
- Record receipt lock gate evidence
- Serialize shared-root loop workers
- Record shared-root gate evidence
- Close loop authority race windows
- Record loop authority gate evidence
- Harden loop authority boundaries
- Record loop authority gate evidence
- Harden PR manager observation and authority
- Record PR manager hardening gate evidence
- Close PR manager witness and path gaps
- Align PR manager integration fixtures
- Split PR manager conflict integration test
- Record Round 34 remediation gate evidence
- Preserve PR manager native path boundaries
- Record Round 35 remediation gate evidence
- Close PR manager authority boundaries
- Centralize workflow claim preflight
- Record Round 36 remediation gate evidence
- Harden PR manager mutation boundaries
- Cover PR reply freshness in loop integration
- Model live PR witness transitions in loop tests
- Record Round 37 remediation gate evidence
- Harden loop authority publication and cancellation
- Encapsulate loop JSON publication policy
- Record Round 38 remediation gate evidence
- Harden loop state review boundaries
- Complete review-thread evidence coverage
- Record Round 39 remediation gates
- Reject unresolved PR merge markers
- Record Round 40 remediation gates
- Harden loop validation and state locks
- Record Round 41 remediation gates
- Harden loop post-work evidence
- Record Round 42 remediation gates
- Harden loop migration cutover
- Align protected lease loss evidence
- Record Round 43 remediation gates
- Bound loop snapshot evidence
- Split loop receipt evidence tests
- Record Round 44 remediation gates
- Harden loop observation cutovers
- Record Round 45 remediation gates
- Preserve precise GitHub deadlines
- Record Round 46 remediation gates
- Record clean Round 47 review
- Close loop review work plan
- Replace no-mod-rs check with Clippy policy

## v0.2.0 - 2026-08-31

### Added

- Add the explicit `rust-library` init preset for a virtual Rust 2024 workspace with one documented, non-publishable library crate and no application, database, frontend, or dev-app state.
- Add the contract-v6 agent-native repository model with checked-in components, actions, profiles, affected-selection policy, immutable content-addressed run plans, durable target runs, and target/profile evidence gates.
- Add `jig check` selectors with `--profile`, `--affected`, `--explain`, and `--fail-fast`, plus repository-aware `jig info` subjects and `jig migration add`.
- Add the `go-react` scaffold preset, `jig-go` repository adapter, Go test workflow, Huma/Chi API skeleton, optional PostgreSQL/sqlc/Goose integration, and generated React client-contract checks.
- Add contract-v5 change-aware work gates with exact plan baselines, strict per-gate path and ignore globs, explicit not-applicable evidence, gate-scoped freshness, forceable gate selection, and opt-in exact-input evidence reuse across plans.
- Generate atomic per-app frontend work tools and path-aware Rust, SQLx, and schema gates while retaining repository-wide checks for explicit full-matrix validation.
- Generate explicit application-contract freshness and public-artifact boundary gates for Rust/React scaffolds and adopted frontend repositories that already own `scripts/contracts.mjs`; keep Jig harness wiring under the distinct `jig-contract` gate.
- Model SQL migration layout as `flat_migrations` or `versioned_artifacts`, preserving flat compatibility while suppressing migration-add contracts and runtime mutation for versioned schema trees.
- Harden the Rust/React OpenAPI split with an optional, independently deployable admin HTTP crate and binary, transactional all-contract generation, public-artifact boundary scans, and request-ID-bearing JSON API errors.
- Generate split Utoipa public/admin OpenAPI contracts and separately owned Hey API TypeScript clients in the Rust/React scaffold.
- Generate a root Rust/React quickstart, a disposable Docker-backed PostgreSQL integration-test command, and an application-owned admin authorizer whose default deployment policy denies every matched route.
- Add status-provider v1 protocol
- Manage repo-scoped dev sessions
- Run and aggregate status providers
- Add interactive status TUI
- Add cancellable status collection
- Standardize JSON errors and work validation
- Add interactive Codex home launcher
- Configure Codex home for loop workers
- Add command availability inventory
- Namespace SQLx project commands
- Add project fields and format v2
- Add controlled read and inject
- Add transparent dotenv exec
- Import onepassword dotenv bundles
- Add rekey and encrypted recovery
- Add home-aware Codex resume
- Evolve repository runtime contract and repair flow
- Add atomic TUI management APIs
- Add vault TUI browser
- Manage vault secrets in the TUI
- Add vault TUI lifecycle tools
- Harden controlled vault TUI output
- Add contextual action palettes
- Add explicit item creation
- Add metadata line editing
- Add metadata quick access
- Harden the generated rust-react stack
- Project usage in home picker
- Add Go backend scaffold
- Enforce Go migration immutability
- Report progress for long-running commands
- Add repository run model
- Project legacy tools as targets
- Plan component targets
- Persist target execution evidence
- Generate component-native v6 contracts
- Gate on target evidence
- Add bounded repository run tools
- Add explainable affected selection
- Configure authoritative command output limits
- Harden contract execution boundaries
- Harden component-native backend policy
- Harden work evidence and gate scope
- Make managed Rust LOC checker self-contained
- Make LOC enforcement template-owned
- Add universal file budget foundations
- Add shared Rust-only scaffold renderer
- Expose rust-library preset
- Complete Rust-only presets
- Ship universal repository file budgets
- Add `jig info --commands` for repository-specific command availability before and after adoption, stable machine-readable status and reason codes, and actionable setup guidance.
- Add `jig adopt --minimal` to render `.jig.toml` and `.agent/` scaffolding without scripts, workflows, or agent context files; stores `harness_footprint = "minimal"` so `jig update` keeps the thin footprint until a full re-adopt.
- Add `.agent/jig-managed-paths.json` as the strict exact-path authority for managed-file retirement; older adopted repositories establish it with an explicit same-footprint re-adopt before updating or contracting.
- Add `scripts/jig doctor` and `scripts/jig info` / `scripts/jig explain` for repo readiness and configuration snapshots.
- Add `scripts/jig work evidence` and the `jig.work_evidence` MCP tool for fresh/stale gate evidence inspection.
- Add `scripts/jig vault run --file VAR=SECRET` for Unix-only secret-file delivery and human-readable vault run summaries by default (`--json` for the full buffered payload).
- Add a private, canonical-repo-scoped dev-session registry plus `scripts/jig dev status` and idempotent `scripts/jig dev stop`, with sanitized human/JSON diagnostics, authenticated supervisor-owned cleanup, and retained fail-closed evidence when cleanup cannot be confirmed.

### Changed

- Breaking: Contract-v6 MCP clients use the stable `jig.inspect`, `jig.plan_run`, `jig.execute_run`, and `jig.cancel_run` surface instead of directly invoking per-manifest execution tools; submitted plans are re-derived from current checked-in authority before execution.
- Keep read-only work-gate, evidence, and status inspection available when a configured tool, repository target, profile, or catalog no longer resolves; report the affected required gate in-band as `unsupported` with a reason while contract validation, execution, and work finish continue to fail closed.
- Make configured checks non-interactive and uniformly supervised for timeout, cancellation, process-tree cleanup, and bounded stdout/stderr capture.
- Let `jig work check` finish configured evidence targets after a legacy check fails so one invocation records complete gate evidence, while preserving a failing batch result and collecting each configured tool error in structured output.
- Rename the generated harness-wiring gate from `contract` to `jig-contract`, clarify that it is not an application API contract check, make optional gates truly optional during contract-v5 default work checks, preserve the all-gate default for older contract epochs, and migrate generated gate policy only through exact identities or the documented `contract`/`tests` aliases.
- Migration: remove the ambient `SCHEMA_DOCS_DIR` override; repositories that used it must persist the same repository-relative value as `schema_docs_dir` in `.jig.toml`, which is now the single generation and freshness authority.
- Breaking: Limit the Jig CLI, generated harness, development proxy, Vault, and owned-process supervision to Linux and macOS hosts; native Windows host support is removed in this release.
- Raise the Jig workspace minimum supported Rust version to 1.88 and lift dependency pins that only preserved Rust 1.85 compatibility.
- Update the generated frontend stack to current compatible exact releases, including Node 24.19.0 LTS with Node 24 types, Astro 7.2.2, Vite 8.2.1, React 19.2.8, npm 12.0.2, pnpm 11.22.0, Yarn 4.18.0, and shadcn 4.18.0; keep TypeScript on its supported peer-major line.
- Require Rust 1.94 in every generated Rust/React workspace, update database variants to SQLx 0.9, and make Doctor reject an older Rust runtime or a SQLx CLI from a different minor line.
- Bootstrap the frontend workspace and create its selected root lockfile before checking PostgreSQL configuration, so database availability no longer blocks frontend setup.
- Keep Codex usage projections fixed to their inspection sample while showing the sample age in the selected-account details.
- Keep available-window projections visible and clearly labeled as partial while withholding recommendations until every returned window has projection metadata; usage samples older than 15 minutes are also excluded from ranking.
- Report human Codex usage as quota remaining with window/reset context instead of the former used-percent/window shorthand.
- Plan dev session management
- Split dev lifecycle modules
- Close dev session management work
- Close status provider aggregation work
- Centralize test repository fixtures
- Share session id validation
- Deny redundant clones and stack arrays
- Inherit package metadata
- Extract owned process runner
- Consolidate duplicated helpers
- Consolidate shared utility helpers
- Apply tier 1 mechanical cleanups
- Apply tier 2 rust cleanups
- Split embedded templates and reorganize test modules
- Modularize CLI output formatting
- Remove obsolete diagnostic results
- Decompose status validation
- Move diagnostic rendering into CLI
- Extract init mutation transaction
- Isolate receipt archival
- Group invalid review context
- Borrow receipt status projections
- Aggregate required gate failures
- Make crate root inference infallible
- Isolate initial template policy
- Centralize root command categories
- Consolidate SQLx command modules
- Extract owned process crate
- Speed up the Rust test suite
- Encapsulate brokered run audit lifecycle
- Extract brokered process supervision
- Split validated vault envelope phases
- Record jig-vault refactor evidence
- Record project vault implementation plan
- Record vault read and inject milestone
- Record transparent vault exec milestone
- Record onepassword import milestone
- Record vault recovery milestone
- Record project vault evidence
- Close project vault work
- Split Codex resume selection phases
- Consolidate Codex home workers
- Encapsulate Codex app-server protocol
- Avoid duplicate source validation
- Clarify capability scope handling
- Close contract v4 review plan
- Centralize generated script inspection
- Type launcher compatibility handoff
- Isolate launcher repair cache lifecycle
- Record refactoring validation receipts
- Record rebase validation prerequisite
- Satisfy changed-file size policy
- Record rebase validation receipts
- Split session discovery modules
- Split oversized vault test modules
- Split oversized test suites
- Isolate resource-heavy vault suite
- Record merge validation receipts
- Model worker recovery states
- Separate protected key modes
- Add exact private output preconditions
- Add one-shot import preconditions
- Encapsulate backend session state
- Add conditional audited edit seam
- Share typed confirmation input
- Remove unused unicode width dependency
- Remove inert snapshot marker
- Extract authenticated state revision
- Centralize mutation commands
- Centralize edit preconditions
- Retain planned import field kinds
- Model import field transitions
- Model failure recovery policy
- Make action dispatch exhaustive
- Type private output conflicts
- Centralize external output policy
- Bind outputs to vault namespace
- Model committed action outcomes
- Make tool activation total
- Separate platform command capabilities
- Add prepared fuzzy search text
- Cache quick access rankings
- Type work gate evaluation
- Isolate doctor signal lifecycle
- Centralize delete display policy
- Share Unix safety primitives
- Cache prepared home search terms
- Record vault tui follow-up evidence
- Record refactoring evidence
- Centralize viewport capability policy
- Encapsulate browse snapshot state
- Index browse metadata projection
- Bound protected input masking work
- Record vault tui hardening evidence
- Model vault home lifecycle state
- Centralize new passphrase policy
- Centralize Ratatui viewport bounds
- Record vault tui refactoring evidence
- Type bootstrap vault planning
- Share typed init preset metadata
- Type init and vault reports
- Split init preparation from execution
- Isolate init orchestration module
- Record vault tui review fix evidence
- Record init refactoring evidence
- Group import preview inputs
- Record master merge verification
- Gate supported Linux and macOS hosts
- Record CI repair verification
- Gate full clippy on macos
- Lint no-default test targets
- Consolidate supported-platform coverage
- Record review verification
- Record green clippy gate
- Record final locked tests
- Record final clippy gate
- Record nested-support clippy
- Record final source gates
- Record platform-boundary gates
- Split vault TUI tests
- Partition vault TUI tests
- Record CI parity checks
- Record final PR gates
- Track dev startup diagnostics work
- Record dev startup validation
- Split startup publication modules
- Track vault path normalization
- Record vault path validation
- Record post-merge verification
- Split oversized modules
- Model runtime diagnosis explicitly
- Name usage snapshot assessment
- Split launcher repair cache lifecycle
- Separate update workflows
- Centralize reset countdown formatting
- Record refactoring verification
- Record usage freshness verification
- Centralize usage freshness state
- Type projection window roles
- Record Codex presentation verification
- Separate quota and projection freshness
- Record freshness hardening verification
- Record latest master verification
- Extract output error classification
- Drop unsupported Windows jobs
- Harden Go backend lifecycle
- Record Go backend validation
- Close Go backend hardening
- Encapsulate app spawn evidence
- Make uncertain liveness explicit
- Record dev recovery verification
- Record cleanup hardening gates
- Split claimed session execution
- Satisfy lifecycle clippy gate
- Close cleanup hardening work
- Open dev invariant hardening work
- Name preflight cleanup evidence
- Separate error kind from recovery evidence
- Separate orphan assessment from probes
- Record dev invariant baseline
- Close dev invariant hardening work
- Plan dev outcome hardening
- Move recovery context to outcome boundary
- Close dev outcome hardening work
- Plan dev stop accounting correction
- Isolate stopped app accounting
- Close dev stop accounting work
- Plan dev outcome composition hardening
- Type stop phase failures
- Close dev outcome composition work
- Encapsulate stop progress
- Harden Go scaffold invariants
- Close Go scaffold hardening
- Harden Go backend review findings
- Close Go review hardening
- Harden Go lifecycle invariants
- Close Go lifecycle hardening
- Harden Go backend boundaries
- Unify backend authoring
- Share client runtime templates
- Close Go boundary hardening
- Record review remediation evidence
- Guard Codex worker lifecycle
- Share bounded authority reads
- Validate execution timeouts
- Type execution progress lifecycle
- Supervise Codex workers as owned processes
- Encode backend-specific plans
- Record execution refactor evidence
- Group refinement execution inputs
- Record supervision hardening evidence
- Tighten status scheduler messages
- Record execution hardening evidence
- Record execution boundary evidence
- Centralize authoritative command supervision
- Record execution boundary verification
- Close execution boundary work
- Record cancellation boundary verification
- Plan lifecycle boundary hardening
- Record lifecycle boundary implementation
- Record lifecycle boundary verification
- Plan Windows surface removal
- Remove Windows supervision backend
- Remove Windows process and file backends
- Remove Windows runtime implementation
- Remove Windows runtime branches
- Remove Windows host policy
- Remove Windows-specific path semantics
- Record Windows removal evidence
- Plan review remediation
- Enforce supported host surface
- Close review remediation work
- Keep migration layout changes within LOC policy
- Centralize semantic tool admission
- Extract tool execution failures
- Retrigger pull request checks
- Track generic monorepo epic
- Split work check batch phases
- Encode gate scope states explicitly
- Split git receipt proof modules
- Split oversized Rust sources
- Record Rust LOC gate evidence
- Complete contract v5 dogfooding
- Share Linux group scanning
- Share nonblocking pipe setup
- Share JSON byte-range scanner
- Share AAD field encoding
- Use one render request DTO
- Share terminal-safe character policy
- Reuse nonblocking descriptor helper
- Centralize passphrase environment names
- Use canonical field kind labels
- Give frontend scaffold named boundaries
- Share ranked fuzzy search terms
- Reduce dogfood suite feedback time
- Scale dogfood suite across host CPUs
- Record LOC action verification
- Close template-owned LOC epic
- Rename Beads epic prefix
- Pin development Rust toolchain
- Centralize scaffold preset capabilities
- Sync local issue state
- Record clean release validation
- Install nextest for releases
- Allow ephemeral release run journal
- Allow `pr_manager` loop workflows to configure the exact Codex home used by unattended repair workers. Conventional bare names resolve deterministically, non-conventional homes require explicit paths, omission continues to inherit ambient `CODEX_HOME`, and same-version loop JSON distinguishes `codex_home_configured` from `codex_home_resolved` without changing the generated contract version.
- Close a Unix process-group late-member race in doctor/preflight probes, supervised development apps, and vault brokered runs. While the exact direct child remains unreaped and pins its PGID generation, forced cleanup now re-sends group `SIGKILL` under the original absolute deadline before each Linux live-member scan or macOS exact sole-leader proof; `ESRCH` and Darwin `EPERM` remain inconclusive, and unpinned numeric-PID stops are not retried.
- Keep generated Rust/React source rustfmt- and strict-Clippy-clean across supported repository names, every database branch, and custom migration paths by isolating rendered crate identifiers behind fixed aliases, rendering dynamic string/macro operands in stable blocks, and narrowly acknowledging the intentional literal-only `concat!` blocks. Reject normalized Rust package stems above Cargo's usable 216-byte generated-artifact boundary before destination mutation, and bound long-name fallback API host labels without changing short-name output.
- Normalize a missing, empty, or exact cache-only real `node_modules` install root to the same dependency-proof state, so ordinary Vite, Vitest, TypeScript, and Playwright caches cannot stale a root-hoisted workspace receipt after bootstrap. Unknown entries, type replacements, nested caches, packages, metadata, symlinks, and launcher bytes/modes remain attested; the v5 stamp and v3/v2 node-modules marker formats remain unchanged, though an older receipt stamped with an already-present cache-only root safely reattests once.
- Route every generated web workflow package script through the configured-app checker boundary, including lint, typecheck, build, coverage, and browser E2E. npm uses an exact current-package execution contract that ignores hostile ambient workspace, global, missing-script, and dependency-omit selectors while preserving explicit application environment plus registry, authentication, layout, peer, and lifecycle policy; Yarn revalidates its authority immediately before execution. User-authored dev commands continue inheriting the caller environment unchanged.
- Keep generated dependency checks portable and identity-safe on the supported Unix shell surface: stock macOS Bash 3.2 handles root and standalone scopes with no workspace-member arguments, Yarn authority enumeration propagates producer failures before stamping, and install coordinators use Bash's owned job table instead of probing a reaped numeric PID. The dependency receipt and node-modules marker versions are unchanged because successful fingerprints and artifact proofs do not change.
- Serialize and reuse cleanly retired doctor signal sessions in long-lived MCP processes while permanently poisoning unsafe retirement, retaining the session guard through restored-signal redelivery, and failing closed if handler quiescence times out after a signal was recorded. Jig-owned Codex capability probes now scrub executable Bash startup, option, trace, and exported-function controls. Existing-destination init uses a conservative two-generations-per-path plus explicit-repeat descriptor budget, allowing the default scaffold under macOS's soft limit of 256 without weakening rollback identity.
- Make generated npm installs immune to ambient dry-run, lock-only, bin-link, workspace-selection, platform, and related install-shaping settings before recording dependency readiness; old receipts from the weaker command contract are invalidated. PostgreSQL browser E2E now uses an Ubuntu service-container runner independently of the repository-wide CI runner, database workflows carry their SQLx metadata authority explicitly, and SQLx 0.8 Rust/React scaffolds reject unsupported custom metadata directories before creating output.
- Follow npm's real dependency authority throughout generated repositories: `npm-shrinkwrap.json` takes precedence over `package-lock.json`, both names schedule and key the relevant workflows, and frozen/bootstrap installs explicitly include development, optional, and peer dependencies despite ambient omit settings. Generated Rust and E2E workflows also watch both supported rustup toolchain filenames.
- Harden Jig-owned Bash probes by removing inherited startup, option, trace, and byte-exact exported-function controls without changing the normal environment inherited by configured repository commands. Linux doctor, vault, and dev-proxy cleanup now check one absolute phase deadline at every procfs/result boundary, and proxy leader exit no longer replenishes TERM or SIGKILL-confirmation time.
- Make native-Windows doctor proxy diagnostics execute the repository launcher through a sanitized Bash boundary, preserving its proxy-capable profile selection. Linux process-group cleanup now carries one absolute deadline through procfs enumeration, stat reads, and fallback membership probes, and generated Node 22 workspaces compile against matching Node 22 typings from one rendered authority.
- Close the final signal and external-process ownership cutovers: post-retirement handlers take the safe conventional-exit claim before stale-generation returns, and doctor supervises SQLx, Codex marketplace, and proxy/service subprocesses under one bounded cancelable session in every feature mode. Windows argv launch now fails when no inspected executable or batch shim resolves instead of delegating a filtered bare name back to ambient PATH lookup; platform-specific regressions, helpers, imports, and metadata predicates compile cleanly on their supported targets, with native Windows default and no-default all-target Clippy enforcing that boundary.
- Close the remaining doctor and path-lifecycle boundaries: one serialized signal owner spans every external check in a doctor invocation, reaps before restored signal redelivery, and permits a later invocation only after clean retirement; proxy JSON has a separate bounded stdout allowance tied to route-state size; escaped-pipe tests use exact PID/start identities and confirmed cleanup. Managed output components now require valid Unicode, Windows PATH search skips drive-relative entries, and foreground termination retires resource/generation state before restoring handlers so a final signal cannot be erased.
- Complete managed-output portability by rejecting Win32-forbidden punctuation, control bytes, and raw backslash aliases before init, adopt, or update mutation. Tooling-only fixture assertions now use fixed-string contract keys, generated API tracing enables its binary target as well as library/HTTP targets, and dev preflight skips only historical checkers that do not advertise dependency readiness.
- Reject Windows drive-relative development executables, retain targeted CTRL+BREAK grace for Job-owned descendants after a wrapper exits, and make termination-session retirement hand late signals to the existing exit claim instead of erasing them. No-default doctor proxy diagnostics now use bounded owned-tree capture, overflowing process deadlines remain genuinely unbounded, and signal/process regressions use atomic markers, kernel-assigned proxy ports, exact identities, and semantic barriers. An explicit `--http-port 0` exposes that ephemeral runtime mode while configured and service ports remain stable and nonzero.
- Make generated Node-version policy fail closed: applicable `.node-version` files must be bounded real regular files reached through stable repository directories and contain one version token, true absence is the only fallback status, and CI writes its pinned fallback only to runner-owned temporary storage. SPA coverage now follows production `src` files instead of enumerating starter modules, generated SQLite locking uses `fs4`, E2E workflow path filters share one template authority, and Bun versions remain YAML strings.
- Preserve ordered doctor semantics across a plain leading `! DATABASE_URL=...` prefix, retain every distinct termination signal observed during one owned SQLx probe while keeping the first reason sticky, and redeliver those signals only after cleanup and handler restoration. Vault supervision now keeps completed capture/observer outcomes ahead of a newly expired deadline and treats platform-proven process-group quiescence as authoritative after a successful direct fallback.
- Resolve Windows `cmd.exe`, `taskkill.exe`, and `icacls.exe` from the native system directory instead of PATH or a hard-coded drive, while requiring an explicit `ComSpec` to be absolute and usable. Generated dependency probes likewise reject missing or relative `ComSpec` values instead of invoking a bare `cmd.exe`. Foreground route cleanup shares one absolute lock deadline across every child, retry, and Drop fallback; process tests use Rust-owned listeners and semantic synchronization instead of Python, free-port handoffs, or scheduler ceilings, and Windows CI pins the generated-test Node runtime.
- Apply portable file-plan collision validation to managed harness-only, adopt, and update outputs even when no scaffold is selected. Remote template clone commands retain a narrow Git transport/authentication environment while repository/object/index/config/trace redirections stay scrubbed and mutating Git commands remain isolated.
- Harden initialization and subprocess authority at the remaining race boundaries: validate both pre-existing and concurrently published Git metadata as the exact destination worktree, preflight the real filesystem's no-replace directory semantics, quarantine identity-checked cleanup entries, and supervise doctor probes until their retained process tree is proven quiescent under one cleanup deadline. Windows foreground cleanup now attempts targeted CTRL+BREAK before its bounded fallback/Job force path, and direct native executables no longer inherit batch-only path limits.
- Make init reject parent-relative and incomplete Windows destinations before prompts or filesystem mutation, canonicalize the deepest existing ancestor, privately stage and atomically publish wholly new repositories, and quarantine existing entries before replacement so rollback restores only exact Jig generations while preserving contention and recovery material. Git initialization now scrubs repository-redirection inputs, uses explicit contained paths, validates self-contained metadata, and publishes without replacement; portable output-collision preflight is O(n log n), and targets without a safe no-replace primitive reject init before interaction. Normalize portable frontend/dev directory identities while keeping canonical filesystem paths through readiness and converting Windows paths only at process spawn.
- Strengthen generated dependency receipts across every authoritative workspace member, content-hash executable launchers, bind pnpm's hook-disabled layout/configuration/environment contract, and exclude only type-checked top-level tool runtime caches from each actual node-modules install root. Dependency queries now preserve their verified-absence versus invalid-authority exit status, pnpm honors the effective `package.json` / `package.json5` / `package.yaml` authority through a bounded hook-disabled parser, and Yarn validates root-lock authority before reporting Node policy. Add explicit dev-only dependency bootstrap guidance and include PID namespaces plus exact worker generations in install ownership. Windows pnpm/Yarn metadata lookup now uses validated `PATHEXT` search, and Bun workflow values are serialized as YAML strings.
- Arm proxy cleanup before startup spawn, preserve graceful handling for the first signal, condition route deletion on exact process ownership, bound unsupported-platform output cleanup, and give Windows Job Objects generation-owned final handles. Astro opts out of agent background mode correctly, and in-memory SQLite pools retain a database-owning connection without idle/lifetime reaping or cancellable pre-acquire health checks; private cache additionally serializes checkouts.
- Treat derived `JIG_DEV_<APP>` coordinates as current-session topology, prefer the managed API origin in generated SPA/admin Vite configs, and make Playwright overwrite both generic and namespaced origins for its isolated real backend.
- Make Windows required-tool PATH lookup prefer validated executable extensions for bare commands while preserving literal-first explicit extensionless paths, preventing an unrelated extensionless file from shadowing an adjacent executable.
- Default new and adopted repos to repo-scoped local vaults with `--no-vault` and explicit `--global` escape hatches; in scoped repos, malformed `.jig.toml` vault policy blocks vault commands instead of falling back to legacy/global vaults, `JIG_VAULT_HOME` is now a vault base, and repo vault homes resolve below `$JIG_VAULT_HOME/scopes/` using a trusted local repo namespace.
- Breaking: Treat whitespace-only `rust_migration_dir` values as invalid during contract checks and report affected migration workflows as needing setup with direct re-adoption guidance instead of claiming they are ready.
- Label the proxy readiness check as `Dev proxy` in human and JSON doctor output so it is distinct from generic network proxies; its stable JSON `id` remains `proxy`.
- Breaking: Make global `--json` cover CLI usage errors and pre-output command failures with a stable error envelope on stdout while retaining nonzero exit statuses; scripts that consumed failures from stderr must read the JSON envelope instead. `prompt get --json` now returns the standard command envelope instead of the bare rendered body. Commands that already emitted JSON do not append a second document, and MCP continues to reserve stdout for protocol framing.
- Breaking: Require exactly one nonblank `--body` or `--body-file` when appending structured-work progress; body-less `work append` invocations must provide progress text.
- Validate structured-work start body sources before durable session mutation, label aggregate snapshot completeness as collection state, and make `state summary` report persisted record/event counts instead of duplicating `work status`. Reorder root help around setup, development, structured work, project data, local services, and agent automation, with a compact common-workflows footer.
- Make scaffolded init validate its destination before wizard or vault interaction and again before mutation, reject a symlink destination plus portable exact, case-folded, file/descendant, and Windows-alias output collisions even with `--force`, publish ordinary files atomically within verified parents, and roll back only empty directories atomically created by the failed init. Existing Windows drive/share roots remain accepted when a denied create can be verified as a real directory. Direct `--frontend-app` metadata now fails during CLI parsing, and init/adopt resolve relative answer files from the launcher invocation directory.
- Make required-tool doctor analysis check recognized external `env`, `nohup`, and `time` wrapper chains plus their terminal target in execution order and under each stage's effective lookup context; preserve unsupported or dynamic wrapper ambiguity instead of falsely passing it, model ordered environment assignment/scrubbing, command-local literal PATH, inherited Bash startup/function state, hidden substitutions, expansion-capable heredocs, and prior dispatch-mutating builtins without exposing configured commands or credentials. External `env` assignments use its nonempty-name grammar, and PostgreSQL capability output must match the complete synthetic invalid-`sslmode` diagnostic on one line.
- Make foreground development startup locks and route publication interruptible, apply explicit app selection before selected-directory resolution, and harden Windows PATH, Job Object, graceful-fallback, and portable Unix termination behavior. Windows app launch keeps canonical containment checks while converting supported drive/UNC paths for child use, tries literal explicit extensionless commands before `PATHEXT`, preserves quoted/non-Unicode PATH entries, and rejects unsafe device namespaces.
- Keep bare `scripts/jig dev` as the launch form and add `--replace` for safe same-repository conflict replacement; cross-repository, unregistered, ad-hoc, and concurrently observed ownership is never terminated or silently taken over.
- Align unattended harness-only/tooling-only examples and fixtures, prove harness-only rendering before fixture stubs are added, exercise the generated SQLx command through a controlled executable, and align empty frontend output declarations, historical admin role inference, and dev-app kind error attribution with the actual generated contract.
- Minimal frontend adoption now retains frontend/dev metadata while deferring TypeScript commands, contract tools, work gates, scripts, workflows, and package validation until full-harness adoption.
- Breaking: CLI commands now print human-readable output by default. Pass global `--json` for structured automation output. The per-command `--summary` flag is removed; scripts that parsed default JSON must add `--json`, and scripts that passed `--summary` should drop that flag.
- Breaking: `jig init`, `jig adopt`, and `jig update` now print human-readable summaries by default and only print their full structured reports when `--json` is supplied.
- Keep `jig init`, `jig adopt`, and `jig update` terminal output human-oriented by default; scripts that consumed the previous implicit JSON output must now pass `jig init --json`, `jig adopt --json`, or `jig update --json` for the full structured bootstrap report. `jig adopt` now previews by default, returns `render_mode = "preview"` until `--write` applies files, confirms interactive writes unless `--defaults` or `--no-input` is supplied, records `.agent/state/adopt-last.json` with backups for overwritten managed files, and reports conflicts in preview instead of blocking before review.
- `scripts/jig work gates` now prints freshness reasons, receipt diffs, changed paths, and plan-state-aware next steps; automation should pass `--json` instead of grepping human text.
- `scripts/jig work receipts` and `scripts/jig vault run` preserve short multiline output previews for readability; automation should pass `--json`.
- Behavior change: SQLx adoption now leaves schema dumps disabled unless `schema_dump_enabled = true` or an explicit `schema_dump_command` is supplied, so first-run `scripts/jig doctor` does not require a repo-owned `scripts/dump-schema.sh` before the repo has implemented one.
- `scripts/jig doctor` now includes the detail for required failing checks and safely verifies that a trusted direct SQLx CLI includes the SQLite or PostgreSQL driver configured by `DATABASE_URL` without exposing credentials or contacting the configured database. Cargo-dispatched SQLx commands remain visible but unverified because aliases, included configuration, home overrides, and wrappers can change the executable Cargo actually runs; fresh scaffolds therefore default to direct `CARGO=cargo sqlx prepare`, which also supplies the dispatcher input required by SQLx CLI 0.9.
- Preset init now resolves `--answers-file` before the wizard and scaffold plan, with one explicit precedence (`CLI > answers file > preset defaults > renderer defaults`) so repository names, branches, package managers, commands, frontends, Git HEAD, and generated workflows cannot contradict one another.
- Generated database bootstrap accepts an exported `DATABASE_URL` without requiring a physical `.env`, orders database setup before bootstrap in next steps, and bounds default PostgreSQL database identifiers to 63 bytes with a stable suffix hash.
- Generated frontend dependency handling now resolves real workspace membership, records a versioned scope-specific readiness fingerprint, rejects unrelated or stale install artifacts in `scripts/jig dev`, and safely waits for verified live installers without recommending deletion of their locks.
- Fresh Yarn 4 scaffolds use the `node-modules` linker, admin Vite apps honor injected `PORT`, and generated E2E workflows safely serialize branch names containing YAML-significant characters.
- Preserve the advertised Rust 1.85 minimum across all targets and features by avoiding let-chains and disabling unused dependency features that raised transitive MSRV requirements.
- Generated Rust workspaces now declare and inherit `rust-version = "1.85"` and use Cargo resolver 3, so lockfiles created by newer Cargo versions prefer transitive releases compatible with the scaffold's advertised minimum.
- SQLx doctor now honors literal command-local `--database-url` and `DATABASE_URL` values before environment/dotenv defaults, redacts inline URLs from reports, and reports ambiguous or heuristic probe results as present but unverified while retaining a blocking known-missing-driver result.
- SQLx doctor now separates executable presence from probe trust: only bare allowlisted tools resolved through canonical non-repository PATH entries are executed, under a scrubbed isolated environment. Explicit, repo-local, relative, symlink-mediated, or shell-ambiguous tools remain present but unverified; PATHEXT lookup, heredocs, guarded cwd changes, and later URL mutations are modeled conservatively.
- Init automation now distinguishes `--defaults` (Rust React, no database, `web`) from strict `--no-input`/non-terminal execution, adds explicit `--preset harness-only`, and rejects minimal-harness/scaffold contradictions before vault or destination writes.
- Answers files with `harness_footprint = "minimal"` now resolve as a complete harness-only init shape in interactive, defaulted, strict, and non-terminal modes, while explicit Rust/database/frontend combinations still fail before writes. Legacy frontend entries recover kind/role from matching dev metadata and historical admin names, then persist both fields.
- Doctor now recognizes and redacts Cargo-dispatched, direct `sqlx`, and `cargo-sqlx` forms including `-D`, retains shell quote and literal cwd context, probes only trusted direct executables, and fails open as `present_unverified` for Cargo dispatch, wrappers, redirects, missing URLs, substituted values, or ambiguous expansion without leaking secrets.
- Generated frontend dependency receipts now prove the selected manager-specific inputs and installed artifact, and a dedicated identity-checked install worker prevents wrapper death, stale metadata, or unverifiable owners from enabling overlapping installs. A verified coordinator handoff no longer expires after an arbitrary scheduler delay; only unresolved identity has a bounded retry window. Fresh pnpm workspaces explicitly disable the global virtual store so local and CI validation share one repository-local layout, and the normalized setting is contract-bound rather than ambient. Only pnpm 10/11's exact-root regular workspace-validation cache files are excluded; symlink, directory, nested-file, executable-shim, package-tree, semantic metadata, and manager-authority changes remain attested. Browser E2E CI uses the same dependency authority.
- Generated frontend dependency scope now follows real manager boundaries: declared root membership wins for npm, pnpm, Bun, and Yarn Classic, while nested Yarn Berry projects remain independent. Unsupported workspace syntax fails closed; receipts cover every member manifest, patch/config input, complete PnP companions, and truly dependency-free installs; install ownership uses timezone-stable process identities.
- pnpm dependency receipts now bind the configured Corepack spec, actual executable/version, shared-lock mode, lockfile stability, and the pnpm 10/11-specific active patch source. The checker supports pnpm's JSON, JSON5, and YAML manifests; disables hooks during metadata queries with the version-compatible npm/pnpm configuration namespaces; rejects inherited overrides, unsafe workspace metadata, traversal, runtime drift, and scope-local YAML patches that standalone `--ignore-workspace` would silently ignore; and retains selected members named like generated output directories. Generated CI resolves the scope-aware pnpm spec and watches authoritative manifests and patch files. Standalone installs continue to ignore inactive parent patch settings. Forced proxy cleanup also attempts an immediately available route lock before honoring cancellation, so dead routes are not left behind unnecessarily.
- Generated package-manager metadata probes resolve native Windows executables and invoke Corepack/npm `.cmd` or `.bat` shims through an explicit, fixed-argument `cmd.exe` boundary, covering pnpm alternate manifests plus Yarn Classic/Berry configuration without the deprecated `shell: true` argument path.
- Rust React init now reserves the case-insensitive `api` dev identity for its backend before prompting or writing files. Generated admin source is clean under its pinned Prettier configuration, the standard lint gate enforces that check, and derived `dist/` output stays excluded from formatting.
- Generated web and E2E workflows provision a fallback Node before invoking the Node-backed scope checker, synthesize a pinned version file only for the checker's explicit no-file status, preserve all other resolver failures and the configured GitHub runner, and invalidate on authoritative patches/PnP artifacts. SPA/admin Vite configs ignore blank origin overrides, Playwright treats blank numeric variables as omitted, and admin theme state is applied before hydration.
- Yarn readiness now supports the bounded generated PnP state formats used by Yarn 2, 3, and 4, defaults the historically omitted ESM-loader setting correctly, and proves only referenced Berry archives or Classic external-cache packages while keeping local workspace source outside dependency readiness.
- Generated real-backend E2E suites scope duplicate `Ready` text to the accessible Rust API card, clear SQLite rollback/WAL/SHM sidecars, and receive a 30-minute CI job budget around Playwright's computed server/test budget. Git Bash dependency ownership uses validated Cygwin/MSYS procfs identity and process-group data instead of unsupported BSD `ps -o` options.
- Generated workflows quote user-controlled branch, runner, app-name, directory, and path scalars; direct Vite launches use strict ports; and adoption gives recognized Vite/Astro scripts precedence over incidental dependencies.
- Foreground development cleanup now distinguishes SIGINT, SIGHUP, and SIGTERM end to end, reports statuses 130/129/143, closes child-exit races, and normalizes ordinary signal-terminated children. Concurrent generated database creation safely reuses the winner's database.
- Unix foreground signal handlers are now installed transactionally for one session and restore the prior dispositions afterward. The first termination reason is sticky; any later termination signal accelerates owned process-tree cleanup without orphaning children or replacing the selected outcome.
- `proxy run` now shares the structured signal/exit contract with `dev`; repeated matching termination accelerates bounded cleanup during blocked startup, and route-cleanup errors no longer discard a failed child's output tail. Database bootstrap requires an exported URL or a real `.env` assignment rather than accepting any `.env` file.
- Scaffold reports now separate frontend execution `kind` from semantic `role`, and rendered shadcn dependency/docs/components metadata comes from the same provenance constants reported by init.
- `scripts/jig work gates` now defaults to the single open work plan, matching `scripts/jig work evidence`; pass `--plan-id` when multiple plans are open or to inspect a closed plan.
- `scripts/jig doctor` now reports missing Codex Jig skills as optional setup instead of blocking overall repo readiness.
- Generated `--preset rust-react` frontend dev scripts remain launch-only; run `scripts/jig bootstrap` to install or refresh the dependency fingerprint before `scripts/jig dev`.
- Generated development apps now launch portably on native Windows: the Rust API uses direct Cargo argv and consumes Jig's injected `HOST`/`PORT`, Astro reads the same values with strict-port behavior and stays foreground under Jig even in agent environments, and npm/Corepack `.cmd` or `.bat` shims run through a validated `ComSpec` boundary while native executables remain direct. Jig assigns each suspended app to a kill-on-close Job Object before resuming it, so descendants remain owned after a batch wrapper exits.
- Frontend dependency preflight now follows the actual selected configured/discovered launch plan, including package-manager `run dev` apps such as Astro, and supervises the readiness checker with a bounded owned process tree. Typed cancellation preserves cleanup and checker failures, inherited Bash startup/function overrides cannot spoof readiness, and bounded pipe capture cannot leave detached readers. Historical four-part `admin` / `admin-panel` frontend entries retain their Admin role, empty migration answers resolve consistently across noninteractive policies, and recopy migrates the former generated SQLx command default.
- Generated SQLite bootstrap creates nested database directories, distinguishes semantic in-memory URLs, canonicalizes filesystem aliases for migration locking, and serializes full migrations across processes, including Windows' platform-specific file-lock contention result. Yarn receipts and workflows now cover the closest in-repository package-manager declaration plus every ancestor config/runtime input; external or dynamic Yarn runtime/plugin authorities fail before Yarn executes, an interrupted worker generation retains its lock while descendants survive, install-lock waiters use cheap ownership polling, and browser E2E CI caches its pinned Playwright browser from root and app dependency authorities.
- Generated SPA TypeScript configuration separates browser and Node globals, rejects identical API/web E2E ports, safely passes matrix directories through the shell environment, and serializes workspace paths as JSON/YAML strings.
- Foreground cleanup now lets any later termination signal accelerate cleanup without replacing the first reason, preserves Unix process-group identity until descendants are stopped, and uses deterministic lifecycle barriers in its real-signal regressions.
- Required-tool doctor diagnostics now treat command-local or persistent `PATH` changes as unverified executable identity, emit nullable presence instead of resolving the wrong ambient tool, and skip SQLx capability probes at that boundary. Windows probe children use a separate console process group so Ctrl-C remains a structured cancellation.
- Generated workflow jobs select Bash explicitly on every configured runner. Real-backend Playwright startup overrides `HOST`, `PORT`, and `BIND_ADDR` together, and private-cache in-memory SQLite pools serialize checkouts onto their one schema.
- Foreground signal registration is process-one-shot, with generation-scoped callbacks and fail-closed retirement; another foreground dev/proxy command requires a new Jig process. Doctor probing instead serializes each complete external-check batch and permits later same-process batches after clean handler retirement; an unsafe retirement permanently disables later batches in that host process. Linux process-group cleanup skips unreadable `/proc` entries only when `getpgid` proves they are unrelated or gone, and any uncertain or empty SIGTERM-phase scan escalates to SIGKILL before post-kill absence is accepted.
- Append-only session state now reads legacy recursively embedded start summaries through an iterative metadata-only compatibility path, while new recent-session references are shallow and cannot grow JSON depth with every `work start`. Committed-checkout fixtures create a bare remote through init/push instead of the intermittently failing local no-hardlinks clone path.
- Replace generated Jig product-version locks with contract-v4 runtime/profile compatibility, contract-keyed caches, explicit PATH-binary trust, and a launcher-only repair path for legacy repositories.
- Treat `_commit` as an installer source locator rather than a runtime product lock: a proven same-contract runtime, including an explicitly recorded repair seed, may satisfy the cache until the configured source state changes.

### Fixed

- Preserve validated scalar `[dev]` settings across init/update rendering and keep generated Vite fallback origins aligned with the configured proxy port and private TLD.
- Keep accepted MCP repository workers alive through transport shutdown, preserve mixed Go and Rust/SQLx contract-v6 models during recopy without imposing scaffold-only CI selectors, reject symlink-redirection in Go component roots, and make generated Go CI resolve nested component module authorities, observe vendored modules and SQL inputs, and reserve Linux for Docker-backed PostgreSQL tests.
- Serialize native migration version allocation and advance collisions by valid UTC seconds so different Goose or SQLx names cannot share a backend version; reject component roots and action inputs under the `.agent/` tree excluded from source identity.
- Keep contract-v6 execution fail-closed across authority changes, source drift, cancellation-poll failures, and work-plan finish; refresh long-lived MCP, status, and UI repository contexts before they consume current configuration.
- Make Vault PTY integration tests own their private controlling terminal so `/dev/tty` sizing and resize-clear assertions stay hermetic under TTY-wrapped gate runners.
- Make run cancellation cursors atomic with queued-event persistence, preserve prior target failures during abandoned-run recovery, reject unsafe run identifiers and live-journal restores, and retain bounded stdout/stderr evidence for configured-command and schema-generator overflow failures.
- Preserve non-UTF-8 untracked paths in schema snapshots, reject truncated Git authority output, and keep receipt-overflow uncertainty anchored to the exact boundary record.
- Preserve both bounded output streams in overflow diagnostics, route native pre-start stops through the shared target finalizer, track Go workspace/module inputs in every generated policy workflow, avoid duplicate frontend artifact scans, and omit database configuration from database-free Go scaffolds.
- Preserve project-owned legacy Go/PostgreSQL `sqlc_check_command` overrides across init and update, validate frontend contract-check app arguments and action working directories before execution, bound archive evidence indexing and fail closed when exact protection cannot be computed, keep superseded duplicate receipt groups closed, terminalize accepted foreground runs after infrastructure errors, and reconcile lease-abandoned runs before applying run-history archival.
- Keep source-epoch trust anchored when a declared worktree-mutating target never executes, and pass schema output directories to Git as literal pathspecs.
- Resolve contract-v6 schema freshness checks through the owning schema-dump action's complete command runner, omit the obsolete duplicate top-level generator from new v6 renders, and preserve executed generator exits as target failures with their child status and output.
- Keep native contract checks behind complete execution authority, require native migration actions to declare their mutating semantics, delegate contract-v6 compatibility aliases to their owning action runners and arity, validate schema action environments and output paths consistently, keep active plan-linked repository runs from racing work-plan closure, and accept built-in action names in multi-selector `jig check` requests regardless of selector order.
- Restore live target phases, stdout/stderr, and heartbeats for foreground contract-v6 checks; preserve feature-specific unavailable-check diagnostics when repository flags are present; expose the bounded count and elapsed time of source observations; revalidate queued parallel targets before they start; and reject synchronous MCP work-check contention without blocking the transport.
- Keep affected frontend public-boundary checks sensitive to their ignored-by-default documentation artifact roots, and reject cyclic component or action dependency graphs when the repository catalog loads.
- Make the changed-file Rust source-size policy a required work gate, and route both local work checks and repository-policy CI through the same merge-base-aware script so work cannot finish with an untested LOC violation.
- Fail closed when a staged deletion is recreated at the same ignored worktree path, preserve non-UTF-8 temporary order-file paths in canonical Git proofs, and omit child exit statuses from unknown gate evidence.
- Frame untracked whole-worktree entries and gate-signature path lists unambiguously; probe only changed Gitlink candidates with byte-preserving literal pathspecs; treat malformed selected batches as reuse tombstones while keeping reused records inert; reject nonliteral generated policy roots while preserving the optional empty migration-directory sentinel; and derive adoption previews from the staged closure gates instead of repository utilities.
- Let the latest exact gate outcome supersede older reusable evidence even when it failed, preserve non-UTF-8 tracked path bytes in legacy whole-worktree fingerprints, and TOML-escape every dynamic generated gate path.
- Select live templates and native identity inputs through one validated checkout/package layout; require an explicit v1 application-contract checker marker before adoption infers required gates; and distinguish diagnostic punctuation from legal punctuation-prefixed sibling paths during root redaction.
- Redact repository-root tokens before common trailing diagnostic delimiters, report failed and cancelled gate evidence in work-check summaries, and refresh embedded template snapshots before hashing the native build identity so refresh builds are fixed points.
- Keep malformed, failed, or cancelled superseding work-check batches as archive tombstones so compaction cannot reveal an older gate pass; make native build-identity inputs emit matching Cargo environment invalidators; require two-sided repository-root redaction boundaries; and complete the generic-fixture privacy migration for historical plans and status-provider examples.
- Make interrupted work-check batches supersede every selected gate with explicit failed, cancelled, or unknown evidence; reject duplicate plan-open records consistently; retire only unchanged generated commands for removed frontend apps; and serialize the final build-policy environment test.
- Pin scoped and whole-worktree Git proofs against external diff drivers, text conversions, and ambient file-mode policy; bound scoped diff output and recursive submodule cleanliness probes; share repository-root redaction across receipts and session summaries without rewriting sibling path prefixes; and migrate previously persisted private absolute paths to neutral markers with an ID-preserving decision record.
- Give serialized Vault TUI integration children their own session and PTY controlling terminal, and wait for the complete activity-modal frame before injecting the close key, so outer terminal ownership cannot make the interaction test lose input.
- Isolate every known-root Git evidence probe from ambient repository, index, object, replacement-ref, namespace, and command-scoped configuration redirects; bound whole-worktree status/binary-diff proofs and entry counts; make dependency-scope preparation safe on Bash 3.2 without a root package; reject root/reserved schema destinations and symlinked native build inputs; redact repository-root spellings before receipt persistence; and keep empty-selection guidance accurate across supported contract epochs.
- Make schema freshness expose ignored and ambient-hidden untracked output and reject non-attestable destinations; include Cargo/toolchain authorities in SQLx scopes; prefer exact generated gates over migration aliases; bind native receipts to target/features/profile/compiler/package/template build configuration; prepare every distinct application-contract dependency scope; and bound changed-path discovery by bytes and entry count.
- Reject evidence reuse from mutating or failed source batches, reuse only direct executed proof, and execute a gate on repeat checks after the current plan has any evidence instead of alternating back to an older plan.
- Include Rustfmt, Clippy, and Nextest configuration authorities in their generated gate scopes, cache baseline-wide Git discovery once per work check, and let an explicitly forced gate execute without claiming closure when applicability cannot be classified.
- Make change-aware gates safe on unborn repositories with an explicit empty-tree baseline; treat Jig config and command manifests as global authorities; hash only classifier-selected literal paths under pinned Git diff settings; include untracked executable mode; refresh generated scopes during readoption; cover every app in application-contract gates; continue refinement after unknown applicability while failing its aggregate verdict; and batch multi-plan baseline/fingerprint collection.
- Treat customized commands behind generated gate tools as conservatively unconditional unless they retain a proven canonical command shape; bind native evidence to the Jig build identity; force tracked mode detection, fully pin Git diff rendering, and chunk large literal path sets; share same-baseline proofs across plans; restore legacy direct `--tool` ordering and duplicates; and label empty-tree baselines in human work output.
- Make native build identities work from both source checkouts and registry packages; require strict generated Cargo/SQLx grammars and exact per-app tool binding; keep schema dump as an explicit mutating utility rather than a required gate; fail closed on dirty gitlinks and untracked embedded repositories; persist arbitrary non-app frontend workspace ownership with exclusions; and store plan-wide changed paths once per work-check batch.
- Classify and prove both staged-index and worktree inputs, reject partially staged scoped evidence, bind schema output ownership to committed literal-path configuration, include migration and public-doc runtime inputs in generated gates, keep overlapping frontend ownership out of ignores, revalidate scopes inside the stable-worktree interval, and distinguish Jig checkouts from packaged dependencies with source-specific sentinels.
- Keep gate applicability and scoped Git fingerprints on one strict glob grammar by rejecting brace expansion, stream unique scoped patches through bounded memory, cache equivalent gate-policy inputs, and batch cross-plan reuse lookup into one receipt scan.
- Cover generated Rust, frontend, application-contract, and public-artifact gates with their command-authority manifests, locks, toolchain/package-manager configuration, patches/plugins, shared packages, and helper scripts.
- Reject v5-only path/reuse policy in contracts v2-v4, retain failed child exit statuses in aggregate work evidence, reject readoption gate-ID collisions with another tool, and align the MCP work-check selector schema with runtime empty-array semantics.
- Let Linux vault restore prepare a crash-durable, verified owner-only missing parent chain for a fresh repo-scoped destination while preserving safe relative path support and the atomic absent-home install boundary; reject unsafe group-writable creation boundaries and traversal through missing components, handle restrictive `umask` values, document retained empty parents plus explicit legacy selection, and keep its contract-v4 fallback compatible.
- Let explicit dev stop and replacement recover definitively dead orphaned session records and exact-owned stale routes without signaling persisted PIDs; persist preflight-cleanup and pre-spawn obligations, distinguish uncertain process observations, preserve ambiguous records by default, add a targeted `dev stop --forget-ambiguous-orphans` repair that never signals stored PIDs or overrides a live or uncertain registered identity, and report successful recoveries with retained app diagnostics and typed forgotten ambiguities separately from blocking warnings.
- Name `scripts/check-webapps.sh bootstrap` in missing-dependency failures, preserve lockfiles across repeat bootstrap, tolerate Astro's top-level runtime cache without reinstalling, approve only the reviewed esbuild install script under npm, and emit Vite configs compatible with its native loader.
- Keep Codex projection age, reset countdowns, staleness, and recommendations live after inspection; keep stale state visible at common terminal widths, avoid claiming a usage sample for incomplete inspections, preserve unexpected window durations in projections, mark sampled remaining quota stale with its projection, show sub-minute resets as `<1m`, expire projections at their first contributing reset, exclude generic fallback buckets from recommendation, derive lone-window roles from duration, and normalize rounded time-unit boundaries.
- Keep dev session cleanup signal-responsive
- Harden Codex resume lookup
- Enforce staged runtime contract
- Preserve reclaimable cache locks
- Retire repair seeds after full refresh
- Propagate authoritative launcher environment
- Make repair cache retirement best effort
- Lock reminder cache mutations
- Diagnose launcher policy drift accurately
- Rate-limit cross-cache source warnings
- Report partial repair seed retirement
- Recommend narrow launcher drift repair
- Preserve actionable retirement retries
- Preserve Rust 1.85 compatibility
- Preserve contract parity declarations
- Gate unix-only test helpers
- Gate platform-specific restore code
- Harden cross-platform vault checks
- Allow trusted root path aliases
- Share trusted root alias policy
- Gate platform-specific tests
- Gate Unix exec process tests
- Avoid stranded nextest group tests
- Canonicalize macOS vault fixtures
- Canonicalize vault lifecycle fixtures
- Canonicalize vault reveal fixtures
- Gate backup formatting import on Linux
- Harden launcher repair boundaries
- Support large terminal buffers
- Partition vault integration suites
- Fail closed after recovery errors
- Preserve protected input semantics
- Stage value file validation
- Bind import commits to previews
- Reconcile lifecycle failures with storage
- Retain activity audit verification
- Skip no-op field kind writes
- Confirm empty text replacements
- Reject Windows reparse value sources
- Strip passphrase env before parsing
- Bind mutations to snapshot revisions
- Erase poisoned session state
- Confirm redaction downgrades
- Discard import plans on cancel
- Preserve derived rename errors
- Bound interactive metadata input
- Confirm import redaction downgrades
- Preserve selection after recovery refresh
- Reconcile vanished vault presence
- Classify private output conflicts structurally
- Protect vault-owned output paths
- Preserve committed operation success
- Reconcile all missing vault failures
- Require plain import shortcuts
- Gate private output by platform
- Keep feedback visible while filtering
- Sanitize delete confirmation labels
- Make unsafe legacy deletion confirmable
- Reject modified form characters uniformly
- Validate value files from one handle
- Suppress hidden undersized input
- Offer restore only for absent homes
- Validate initialization before side effects
- Align input and render viewports
- Preserve utf8 at peek boundary
- Expose entries for group filters
- Cancel import preparation safely
- Gate input by visible screen layout
- Resolve split peek boundary writes
- Keep compact lock flow usable
- Avoid inferred Windows CI runners
- Clarify supported runner fallback
- Refine runner inference diagnostics
- Complete platform inference review
- Close final platform review gaps
- Preserve startup failure causes
- Normalize verified macOS root aliases
- Move output conflict path
- Age remaining quota with snapshot
- Label sub-minute reset countdowns
- Preserve usage freshness cues
- Retain unexpected window durations
- Expire quota independently of projections
- Preserve compact rows at minimum height
- Satisfy cross-platform PR gates
- Normalize Windows Git template paths
- Keep legacy modules LOC neutral
- Normalize staged Git repository paths
- Normalize staged Git metadata path
- Normalize atomic publication paths
- Release descendant handles before publish
- Enforce application contract drift
- Unify database bootstrap lifecycle
- Harden generated CI prerequisites
- Harden scaffold edge cases
- Recover dead orphaned sessions
- Clear confirmed failed spawns
- Preserve uncertain process liveness
- Distinguish uncertain PID status
- Add explicit ambiguous orphan repair
- Preserve orphan recovery evidence
- Persist preflight cleanup obligations
- Make ambiguous cleanup repair explicit
- Persist completed preflight cleanup
- Finalize every claimed session outcome
- Show dev recoveries on stopped outcomes
- Persist all confirmed preflight cleanup
- Retain recoveries on launch failures
- Derive status from one observation set
- Retain pre-claim recovery evidence
- Stabilize structured failure envelopes
- Describe ambiguous orphan repair scope
- Count apps retired by control path
- Preserve stop recovery failures
- Preserve primary preflight failures
- Preserve stop warnings on failure
- Centralize scaffold preset invariants
- Validate Go modules before side effects
- Align scaffold bootstrap lifecycle
- Harden generated CI portability
- Derive Go remediation from authority
- Type backend selectors
- Preserve migration policy paths
- Centralize Go module naming rules
- Align preset menu aliases
- Validate backend-specific agent guides
- Isolate migration bootstrap lifecycle
- Join graceful API shutdown
- Reprompt invalid Go modules
- Disable unresolved schema links
- Bound version authority reads
- Harden generated shell checks
- Enforce backend-specific scaffold inputs
- Version backend configuration
- Use go.mod as toolchain authority
- Isolate Rust naming rules
- Explain unavailable checks
- Verify generated API clients
- Show text field input safely
- Harden toolchain and CI boundaries
- Harden generated backend contracts
- Centralize execution signal ownership
- Decouple progress transport from supervision
- Bound supervised execution output
- Balance execution phase lifecycles
- Record supervised command failures
- Propagate operation cancellation
- Flush progress before retiring signals
- Make process output overflow policy explicit
- Preserve cancellation through work checks
- Bound status provider scheduling
- Preserve pre-start cancellation semantics
- Enforce fatal overflow after final drain
- Scope freshness to source tree
- Harden repository execution boundaries
- Close repository execution review gaps
- Make repository execution policies explicit
- Make worker transcript policy explicit
- Supervise native schema execution
- Supervise GitHub loop commands
- Reserve structural progress capacity
- Make lifecycle reporting truthful
- Reduce repository action bug surfaces
- Preserve cancellation across PR repair boundaries
- Respect durable command commit boundaries
- Separate worker results from provider transcripts
- Supervise PR manager git boundaries
- Bound progress delivery during shutdown
- Reduce repository execution bug surfaces
- Release stderr ownership on progress timeout
- Persist PR repairs after push commit
- Reconcile ambiguous review thread mutations
- Make runtime signal policy explicit
- Harden repository execution invariants
- Harden repository review boundaries
- Restore realpath fallback
- Preserve status provider v1 paths
- Supervise Git probes
- Resolve comprehensive review findings
- Keep receipt finalization cancellable
- Bound authoritative result while running
- Make supported-host inventory fail closed
- Close low-risk review findings
- Separate support policy from release history
- Preserve tool errors across progress flush
- Decouple result inspection cadence
- Enforce migration admission by tool identity
- Preserve legacy migration tool requirements
- Snapshot local templates through Git transport
- Make repo-scoped restore portable
- Align schema freshness action execution
- Preserve repository action authority
- Validate native action semantics
- Serialize plan-linked execution
- Close repository identity gaps
- Preserve durable mixed repository execution
- Bind generated CI to authored capabilities
- Bind managed CI to exact targets
- Preserve authored mixed backend answers
- Track aggregate frontend inputs
- Enforce repository execution isolation
- Close checkout isolation gaps
- Preserve authored bootstrap authority
- Preserve projected repository state
- Preserve execution liveness and Go inputs
- Rebind compatibility and CI authority
- Default mixed Go migrations from adapters
- Fail closed on v6 execution authority
- Preserve migration version ordering
- Verify run archives before rewrite
- Preserve native pre-start cancellation
- Preserve source and Go root authority
- Root Go scaffold outputs by authority
- Align nested Go contract paths
- Make repository action CI portable
- Require Rust LOC work gate
- Compile vault PTY setup on macOS
- Harden repository execution coordination
- Complete upstream contract integration
- Gate Linux-only context import
- Treat LOC roots as literal paths
- Allow LOC checks before Rust exists
- Harden LOC action cutover
- Harden rust-library preset
- Align file-budget launcher scope
- Remove cache paths from agent map
- Use canonical test module layout
- Normalize macOS adoption fixture paths
- Handle macOS temporary path aliases in tests
- Publish every workspace crate

### Security

- Supervise brokered vault commands with a retained process-tree identity and one wall-clock deadline: Linux/macOS leaders remain unreaped until their isolated group is signaled, Windows children enter a kill-on-close Job Object before resume, unsupported targets fail before execution, and nonblocking capped output drains cannot hang on inherited pipes or signal a recycled PID/PGID. Non-consuming Unix observation distinguishes exit, signal, stop, trap, and continue records; macOS accepts group `EPERM` only after an atomic snapshot proves the exact exited leader is the sole remaining member.
- Apply the same retained-identity proof to macOS development-app cleanup: stopped, trapped, and continued leaders remain running, and group `EPERM` is accepted only after an atomic snapshot proves the exact exited-unreaped leader is the sole member. Additional members remain pending through bounded confirmation so transient zombies can drain while live unsignalable members still fail closed. Lifecycle regressions no longer probe a recyclable numeric process group after reaping its leader, recover their serialization lock after an earlier panic, and release test helpers before reporting cleanup failures.
- Treat only `ESRCH` as proof that an owned process or process group is gone; `EPERM` and unexpected probe failures remain live/unverified so cleanup and dependency-lock recovery fail closed instead of signaling or stealing a recycled identity.

### Documentation

- Document project vault workflows
- Preserve repair retirement diagnostics
- Plan the vault TUI delivery
- Record vault TUI verification
- Close vault TUI work
- Plan vault TUI hardening
- Record vault KDF evidence
- Close vault TUI hardening work
- Plan vault TUI review hardening
- Close vault TUI refactoring work
- Plan vault TUI boundary hardening
- Close vault TUI hardening plan
- Record vault TUI hardening evidence
- Plan vault TUI review fixes
- Close vault TUI review plan
- Record vault TUI review evidence
- Plan vault TUI final hardening
- Plan vault TUI interaction polish
- Close vault TUI polish plan
- Plan vault TUI design hardening
- State hardened file boundaries
- Define supported host platforms
- Remove downstream project references
- Require generic open-source fixtures
- Record state redaction migration
- Make receipt redaction explicit
- Mark retained unsupported host paths
- Anonymize private project references
- Correct verification summary
- Close stop progress work
- Complete backend key reference
- Harden Go review findings
- Close review remediation
- Define agent-native repository model
- Map agent-native migration
- Define execution supervision boundaries
- Define hardened execution boundaries
- Close agent-native migration
- Record freshness verification
- State Linux and macOS support only
- Record review remediation outcome
- Align remediation slice count
- Plan execution review hardening
- Record execution review evidence
- Plan review boundary hardening
- Record boundary hardening evidence
- Record migration layout validation
- Record migration layout pull request
- Plan migration admission hardening
- Record migration admission verification
- Plan Rust-only presets
- Harden Rust preset delivery plan
- Make Rust preset plan implementation-ready

### Tests

- Move doctor tests beside module
- Move adopt inference tests beside module
- Move git bootstrap tests beside module
- Move path bootstrap tests beside module
- Move prompt registry tests beside module
- Move child lifecycle tests beside module
- Move windows launch tests beside module
- Move cleanup tests beside module
- Move dev session tests beside module
- Tolerate parallel KDF load
- Exercise runtime boundary fixtures
- Gate Unix launcher repair fixtures
- Cover cross-cache warning rate limits
- Pin repair retry diagnostics
- Make non-UTF8 import coverage portable
- Use low-cost KDF fixtures
- Gate Linux restore assertions
- Gate Linux-only restore lifecycle
- Keep root notice coverage modular
- Include TUI in vault platform policy
- Drive universal activity search
- Characterize init output contracts
- Isolate init report characterization
- Replace downstream acceptance fixture
- Drain large picker terminal output
- Drain vault TUI output during shutdown
- Synchronize vault browser resize
- Isolate Git fixture environment
- Split adoption inference tests
- Use generic adoption fixture names
- Harden PTY process waits
- Clarify test synchronization boundaries
- Share PTY drain helpers
- Isolate shared PTY support
- Nest shared PTY support
- Document cross-platform fixtures
- Harden macOS platform coverage
- Serialize dev lifecycle process tests
- Cover physical macOS paths
- Stabilize macos signal helper readiness
- Set Git Bash PATH in shell
- Lock down legacy cleanup fallback
- Align schema v3 integration fixture
- Isolate PTY integration timing
- Centralize PTY watchdogs
- Reap children on failure
- Isolate terminal test phase
- Avoid ambiguous escape input
- Await activity input readiness
- Retry modal close input
- Assert the next modal state
- Await preview clear acknowledgement
- Retain aggregate failure output
- Cover verbose refinement evidence
- Assert semantic review and activity boundaries
- Stabilize lifecycle boundary verification
- Poll progress child without SIGCHLD waiter
- Isolate nested CLI fixtures from launcher context
- Isolate PTY browser from KDF contention
- Keep loaded PTY watchdog bounded
- Isolate PTY suite process
- Make worker overflow fixture deterministic
- Cover dual-failure handler wiring
- Make macOS path assertions portable
- Inspect PTY state through master descriptor
- Isolate git receipt environment mutations
- Scope non-UTF-8 path fixtures off Apple
- Create vault PTYs portably
- Handle revoked macOS PTY after exit
- Make Go format check hermetic
- Canonicalize macOS report destination

### Other

- Add generated gitignore template
- Implement V2 repo-scoped vault model for init, adopt, and vault commands
- Refactor bootstrap answers into modular structure with dev and vault submodules
- Make jig launcher POSIX sh compatible
- Make jig update output human by default
- Refactor doctor output to distinguish required and optional setup steps
- Add prompt registry and management CLI commands
- Add test execution and prompt registry improvements
- Add landing page and improve bootstrap/scaffold structure
- Update bootstrap scaffolding and Rust-React template configuration
- Refactor CLI and command modules into focused submodules
- Refactor dev-proxy service module into focused submodules
- Add loop orchestration runtime
- Update loop orchestration, CLI output, and documentation
- Add runtime config module and refactor bootstrap orchestration
- Extract loopback UI into dedicated jig-ui library crate
- Add full-stack scaffold E2E and harden Jig workflows
- Add error page template and improve proxy server configuration
- Add TanStack Router integration and refactor frontend scaffolds
- Refactor jig dev command for foreground process control and signal handling
- Remove leading blank lines from moved tests
- Normalize moved test files
- Refactor state record storage boundaries
- [verified] Fix Rust 1.97 release lints
- [verified] Fix Linux release test build
- [verified] Repair release gate regressions
- [verified] Apply release formatter output
- [verified] Serialize release test gate
- [verified] Handle non-UTF-8 Linux process names
- [verified] Make launcher test release-version aware
- [verified] Remove legacy service module filename
- [verified] Fix optional installer feature argument
- [verified] Report fixture validation failures
- [verified] Make fixture version assertion release aware
- [verified] Remove fixture ripgrep dependency
- [verified] Preserve fixture failure status
- [verified] Identify crates.io release probes
- [verified] Allow complete release validation
- [verified] Stabilize command inventory checks
- Fix test isolation and preflight regressions
- Fix cross-platform CI failures
- Fix remaining Windows CI checks
- Fix Windows clippy and test isolation
- Preserve discovered repository path identity
- Align platform CI with native test support
- Serialize Codex signal integration tests
- Report slow tests without premature termination
- Stabilize concurrent state validation
- Record final test receipt
- Isolate Codex signal integration tests
- Isolate macOS signal test runner
- Use native test harness on macOS
- Serialize Git environment test
- Keep template test within size policy
- Harden Rust React scaffold QA paths
- Upgrade generated apps to SQLx 0.9
- Preserve stop partial progress
- Harden execution supervision boundaries
- Close execution boundary gaps
- Unify execution policy boundaries
- Model SQL migration layouts explicitly
- Trim generated Jig config output
- Fix Rust 1.98 CI lint failures
- Record final CI work-check receipts
- Harden launcher test against ETXTBSY
- Design universal repository file budgets
- Finalize universal file-budget delivery graph

## v0.2.0-beta.1 - 2026-05-23

### Added

- Add `scripts/jig doctor --summary` and `scripts/jig info` / `scripts/jig explain --summary` for repo readiness and configuration snapshots.
- Add `scripts/jig work evidence --summary` and the `jig.work_evidence` MCP tool for fresh/stale gate evidence inspection.
- Add `scripts/jig vault run --file VAR=SECRET` for Unix-only secret-file delivery and `scripts/jig vault run --summary` for a human brokered-run summary.
- Add Jig local development proxy commands for stable repo-scoped dev hostnames, HTTP/HTTPS forwarding, WebSocket support, workspace app discovery, local certificates, and service file generation.
- Add `scripts/jig dev` and `scripts/jig proxy {start,stop,list,prune,run,alias}` runtime flows for supervised app processes, aliases, and route listing/pruning.
- Add `scripts/jig proxy cert {generate,status,trust,untrust}` and `scripts/jig proxy service {install,status,uninstall}` for certificate trust management and user service installation; trust-store mutations require `--accept-trust-scope`, and `proxy service install` requires `--accept-service-scope`.
- Enable the `dev-proxy` Cargo feature by default while preserving `--no-default-features` builds for contract/MCP-only consumers.

### Changed

- Extract tests into dedicated modules
- Breaking: `jig init` and `jig adopt` now print human-readable summaries by default and only print their full structured reports when `--json` is supplied; `jig update` keeps its existing JSON default.
- Default release builds of `jig init` and `jig adopt` to the official `jig-sh` template source pinned to the installed Jig version's release tag; unreleased or dirty local builds now use templates embedded in the binary when `--template` is omitted, with a checked-in snapshot for packaged builds and generated launchers that reuse a same-version `jig` on `PATH` and require `JIG_INSTALL_ALLOW_EMBEDDED_SOURCE_FALLBACK=1` before falling back to configured or official install sources. `--template /path/to/jig-sh` and `--vcs-ref <ref>` remain available for explicit checkout or remote template code.
- Keep `jig init` and `jig adopt` terminal output human-oriented by default; scripts that consumed the previous implicit JSON output must now pass `jig init --json` or `jig adopt --json` for the full structured bootstrap report. `jig adopt` now previews by default, returns `render_mode = "preview"` until `--write` applies files, confirms interactive writes unless `--defaults` or `--no-input` is supplied, records `.agent/state/adopt-last.json` with backups for overwritten managed files, and reports conflicts in preview instead of blocking before review. `jig update` continues to print JSON by default.
- Stop generating placeholder crate-level `AGENTS.md` files during adoption; `scripts/jig check agent-guides` now validates existing crate guides instead of requiring low-signal stubs for every crate.
- Remove generated Makefile support and hard cut the runtime to command-backed `scripts/jig` execution. Root `Makefile` files remain project-owned during adoption.
- Route generated TypeScript/web checks through direct `scripts/jig check typescript-*` commands backed by `scripts/check-webapps.sh`.
- Change the default generated `bootstrap_command` from `make deps` to `cargo fetch` so default command-backed repos do not require a project Makefile. Repos with web apps should set an explicit `bootstrap_command` when bootstrap must install web dependencies.
- Render schema-check commands, tools, and gates only when both SQLx and schema dumps are enabled; SQLx-only repos keep `sqlx-check` and migration support without a disabled placeholder schema gate.
- Command-backed `.jig.toml` `*_command` values now run through non-login `bash -c`; put any required toolchain setup in the configured command or project-owned scripts. `scripts/jig bootstrap` is available in supported command-backed repos.
- Generated Cargo command defaults now skip with exit 0 and a stdout note when no root `Cargo.toml` exists, so harness-only repos can verify immediately after `jig init`.
- Regenerating defaults with `jig update --recopy` rewrites `bootstrap_command`, `rust_fmt_check_command`, `rust_clippy_command`, `rust_test_command`, and `rust_test_locked_command` to the no-root-`Cargo.toml` skip form unless the repo has customized those answers.
- `scripts/jig work check` now rejects unknown or closed plan IDs before running tools; `scripts/jig work gates` still reports status for any existing plan, including closed plans.
- `scripts/jig work gates` and `scripts/jig work evidence` keep top-level `ok` as command success and expose gate health through `overall`, `gates_ok`, and per-gate `status`.
- `scripts/jig work gates --summary` now prints freshness reasons, receipt diffs, changed paths, and plan-state-aware next steps; text-grepping scripts should use default JSON instead.
- `scripts/jig work receipts --summary` and `scripts/jig vault run --summary` preserve short multiline output previews for readability; automation should read the default JSON output.
- `scripts/jig vault secret set NAME` now defaults to hidden terminal input when run interactively; non-interactive callers must pass `--value-stdin`.
- `scripts/jig dev` now prints a compact APP / URL / STATUS / PID table and dev-proxy failures include more specific likely-fix guidance.
- Release automation that builds Jig from a git checkout should fetch tags before building, or set `JIG_ASSUME_RELEASE_BUILD=1` after validating the workspace version and release tag.
- BREAKING for local dogfooding: resolve `JIG_DEV_BIN` directly instead of copying it into the Jig cache, so local runtime changes use the current development binary after version validation.
- Hard-fail `scripts/install-jig.sh` when `JIG_DEV_BIN` is set but missing, non-executable, or resolves to a binary whose version does not match the generated repo instead of falling back to cached runtime selection. Direct callers of `scripts/install-jig.sh` should use `scripts/jig`, set a matching `JIG_DEV_BIN`, unset it, or run the normal cached installer path.
- Split the local development proxy runtime into the `jig-dev-proxy` workspace crate used by the `jig-sh` CLI.
- Refuse to share an unrelated proxy found on the requested HTTP port unless it is registered in the same proxy state directory.
- Proxy list/status output now includes loopback health-probe fields such as `health_pid`, `handshake_ok`, `pid_matches_proxy`, and `running`.
- Prune legacy live process routes that do not have process start tokens on platforms where Jig can verify process start identity.
- BREAKING: Strictly reject unknown `.jig.toml` config fields so typos and stale local config fail fast.
- Migration note: remove or rename unknown `.jig.toml` keys reported by the load error before rerunning `scripts/jig`; previously ignored local keys now block startup. This applies to top-level keys plus `[work]`, `[agent_tooling]`, `[agent_tooling.codex]`, `[dev]`, `[[dev.apps]]`, and legacy `[[frontend_apps]]` entries.
- BREAKING migration note: Jig now rejects new `schema_dump_enabled = true` answers unless `sqlx_enabled = true`; `jig update --recopy` normalizes legacy SQLx-disabled repos that still have `schema_dump_enabled = true` back to `false`.
- `jig-sh` now enables the `dev-proxy` feature by default, which pulls in the TLS/HTTP proxy stack for library consumers unless they opt into `default-features = false`.
- MCP/contract-only consumers can build with `default-features = false`; in that profile, `dev` and `proxy` still parse but return clear unsupported-feature errors instead of linking the proxy stack.
- Keep `web_package_manager = "bun"` as the default for legacy `[[frontend_apps]]`; configure `dev.apps` or set explicit commands when legacy apps should launch with another package manager.
- `jig init` and `jig adopt --defaults` now default omitted SQLx answers to a tooling-only profile unless a migration directory is supplied, emit a note about that inference, and keep noninteractive adoption usable without extra SQLx flags.
- Behavior change: SQLx adoption now leaves schema dumps disabled unless `schema_dump_enabled = true` or an explicit `schema_dump_command` is supplied, so first-run `scripts/jig doctor --summary` does not require a repo-owned `scripts/dump-schema.sh` before the repo has implemented one.
- `jig adopt --json` now reports retired cleanup paths separately as `adoption_profile.retired_managed_files` instead of mixing them into active `managed_files`.
- `jig init --json` and `jig adopt --json` now expose the managed-file summary as `render_report`.
- Backend-only adoption no longer writes disabled web workflow/scripts; previously generated backend-only web scaffolding is now treated as retired managed output during refresh.
- Generated frontend coverage enforcement now uses `scripts/enforce-coverage.cjs` so ESM packages with `"type": "module"` can run the gate; old `scripts/enforce-coverage.js` is retired, and generated guidance now names the required `coverage/coverage-summary.json` artifact.
- `jig adopt` now detects nested Rust crates even when a repo has no root `Cargo.toml`, and generated Rust check commands run each inferred nested manifest instead of reporting a false skip.
- `scripts/jig doctor --summary` now includes the detail for required failing checks, and required-tool probing recognizes `cargo sqlx` as needing the `cargo-sqlx` subcommand.
- `scripts/jig work gates --summary` now defaults to the single open work plan, matching `scripts/jig work evidence --summary`; pass `--plan-id` when multiple plans are open or to inspect a closed plan.
- `scripts/jig doctor --summary` now reports missing Codex Jig skills as optional setup instead of blocking overall repo readiness.
- Behavior change: repo-local `scripts/jig` launchers now run the Jig binary from the owning repository root even when invoked by absolute path from another current directory. This makes check/dev/proxy/agent commands consistently operate on the owning repo; `jig init`, `jig adopt`, and `jig update` still resolve relative destination/template paths against the caller's original directory.
- Require `--accept-trust-scope` before installing the Jig Dev Proxy local CA through the platform trust tooling.
- Vite proxy host support relies on Vite's `__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS` compatibility hook; configure Vite `server.allowedHosts` explicitly if a Vite release changes that hook.
- Windows builds parse and run non-certificate proxy flows, but automatic HTTPS certificate generation/trust remains unsupported until owner-only ACL hardening for private key files is implemented.
- Document `JIG_PROXY_STATE_DIR`, proxy CA trust scope, and local dev proxy usage more explicitly.
- Generated `--preset rust-react` bootstrap commands now install generated frontend app dependencies before `scripts/jig dev` runs them.
- Generated `--preset rust-react` frontend dev scripts now install missing app dependencies before launching the dev server, so a fresh scaffold can run `scripts/jig dev` even before an explicit `scripts/jig bootstrap`.

### Security

- `vault run --file` writes each secret to a private Unix `0600` temp file under a `0700` temp directory, wipes brokered temp files before normal cleanup, and removes the temp directory when the brokered process exits; this promotes `tempfile` to a runtime dependency of `jig-vault`.
- Harden proxy stop, certificate writes, CA regeneration, and TLS handshake behavior for local development sessions.
- Harden Vite argument handling, including rejection of mismatched explicit Vite port flags, backend response parsing, WebSocket proxy-header scrubbing, and route-cache invalidation.
- Harden LAN proxy exposure, alias registration, workspace discovery traversal, process-route liveness checks, and route persistence.
- Harden state directory permissions, service-file quoting, and local proxy shutdown behavior.
- Harden background proxy startup, runtime file replacement, request-host validation, installer locking, private-key reads, and workspace config file reads.
- Reverify process-route listener ownership while holding the route lock, restore the previous route file after failed route publication, isolate service temp paths, harden certificate/trust temporary reads, prefer recorded template commits for remote runtime installs, and defer release tag pushes until all crates publish successfully.
- Treat template source metadata as a runtime-install trust boundary: recorded hex `_commit` values pin the exact remote Jig revision used by `scripts/install-jig.sh`, and contract checks now keep the installer script and template mirror in sync.
- Bound the Jig Dev Proxy local CA lifetime to two years, avoid broad bare-TLD CA constraints for non-`.localhost` TLDs, and verify macOS trust installation before recording Jig's trusted-CA marker.
- Reject backend response headers with whitespace before the colon, retry transient TLS leaf cert/key rotation mismatches, escape `$` in systemd `ExecStart` values, fail closed on oversized workspace glob expansion, and extend proxy state lock waits.
- Document that shell-form `[[dev.apps]].command` and top-level `.jig.toml` `*_command` values are trusted repo-configured shell execution; prefer `argv` when app arguments should be passed literally.

### Other

- Implement scripts/jig agent doctor/bootstrap for Jig skills setup
- Migrate .jig configuration from YAML to TOML format
- Add GitHub Actions release workflow and CHANGELOG
- Add goal command for structured work harnesses with validation contracts
- Implement goal work harness with input validation and normalization
- Implement local development proxy with HTTP/HTTPS, process supervision, and multi-app support
- Improve README clarity, structure, and documentation
- Default jig init and adopt to official template source; add CONTRIBUTING guide
- Add build-time template pin policy for released vs unreleased Jig builds
- Upgrade jig contract to v2: command-based tools and enhanced validation
- Add progress tracking to bootstrap operations with formatted terminal output
- Add policy module for repository validation checks
- Release v0.2.0-beta.1 with policy module and version management updates
- Enhance CLI, agent runtime, and installation workflows
- Add help text with examples to CLI commands
- Add agent guides and improve launcher binary resolution
- Improve CLI UX and developer onboarding experience
- Add --print-plan-id and --no-receipt flags for improved CLI ergonomics
- Consolidate check commands under unified check subcommand
- Refactor CLI command handling, test organization, and runtime improvements
- Implement Jig Vault - encrypted secret management and brokered execution
- Refine jig work planning and gate handling
- Improve harness-only defaults and work summaries
- Hide SQLx unchecked queries TODO generator command from help
- Split Jig feature metadata crates
- Remove Makefile-backed jig runtime support
- Improve Jig developer workflow diagnostics
- Add developer workflow goal harness and enhance diagnostics
- Improve jig adopt UX defaults
- Improve adopt inference diagnostics
- Improve adopt inference reporting
- Improve adopt UX and embedded templates
- Add Codex review gates and state archive
- Improve adoption and work status UX
- Improve adopt inference and reporting
- Add rust-react scaffold templates
- Improve init preset discovery UX

## v0.1.0 - 2026-05-12

### Added
- Scaffold agentic-rust-kit
- Add jig CLI tool and migrate to jig.sh branding
- Add template mode support for local git templates
- Add agent planning and workflow infrastructure
- Add state-summary tool and enhance receipts filtering
- Add block-managed root AGENTS.md to preserve repo-specific content during adoption

### Fixed
- Address extraction review findings
- Persist full copier template ref
- Unify kit config and update flow
- Make template source normalization safe

### Changed
- Split bootstrap module into separate concerns
- Split state module into separate concerns
- Extract tool definitions and remove memory tools from contract
- Extract bootstrap module concerns into separate files
- Improve encapsulation in template_source module
- Extract request parsing into runtime/requests module
- Extract work dispatch logic and improve runtime architecture
- Improve type safety, reduce bootstrap test cost, and organize runtime modules
- Move MCP tests to tests/mcp module and add Cargo.toml metadata

### Documentation
- Make copier update example noninteractive
- Distinguish recopy from update
- Make recopy noninteractive

### Tests
- Make fixture update check clean
- Fix update assertion
- Drop pyyaml dependency
- Add fixture infrastructure and agent documentation
- Refactor receipt creation and add plan state validation tests

### Other
- Improve work gate validation and receipt tracking
- Settle Cargo workspace in fixtures and document gate evidence requirements
- Add release script and normalize jig-sh package name
