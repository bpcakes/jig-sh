# Agent providers

Antigravity, Claude, and Codex implement the internal `AgentProvider` interface in
`crates/jig-agents/src/agent_provider.rs`. Their CLI parsers dispatch homes, launch,
and resume requests to `crates/jig/src/cli/agent_run.rs`. The common workflow checks usage
support and JSON/launch combinations, supervises inspection, builds the picker,
revalidates the selected configuration, emits dry runs, and executes prepared
commands through the transparent child launcher.

## Provider responsibilities

Each provider supplies metadata (command/display names, executable and override
variable, usage support, plain-list inspection policy, and primary subscription
bucket), a provider-owned `Home` type, and implementations of these operations:

- `resolve`: interpret an explicit CLI home argument.
- `discover`: return choices with display metadata and an optional inspection source;
  `InspectionMode` explicitly chooses interactive or headless credential policy.
- `revalidate`: check the chosen configuration after an interactive wait.
- `prepare`: build exact native argv/environment and the existing dry-run JSON report,
  without launching, reading credentials, or inspecting usage.
- `homes_report`: produce the provider's public report with cooperative cancellation
  and optional progress notifications.

Providers own report schemas and inspection scheduling because existing contracts
differ. Codex plain listing inspects accounts through its app-server; Claude plain
listing only discovers directories, and `--usage` opts into credential/network
access. Antigravity lists directories and uses its native `agy usage --json` command for inspection. For an alternate home, the prepared command retains a directory handle through its `launch_check`, which verifies file-login support and rechecks the directory identity before handoff. Both checks run with cooperative cancellation.

Claude's picker waits up to 30 seconds for a Keychain permission dialog;
headless inspection reads through the same tool, which may briefly show that
dialog, but stops waiting after two seconds. These policies remain in provider
adapters rather than the common CLI.

`SessionProvider` is an optional extension implemented by Antigravity, Codex, and Claude for
session-home lookup; like `homes_report`, it takes a cancellation callback, and
the CLI owns the process-wide signal supervision around it. Other providers do
not need a dummy implementation. Codex asks each home's app-server for the
thread; Claude looks for the transcript file in each home's `projects`
directory. Antigravity checks both current and legacy conversation filenames under its CLI state directory. All three resume automatically only when exactly one home matches and
lookup coverage was complete. Each CLI adapter supplies its native session selector,
validation, and progress messages through `ResumeProvider`. The shared
[resume runner](../crates/jig/src/cli/agent_run/resume.rs) validates the request
before resolving an explicit home or supervising lookup. It passes the native
selector and normalized session ID ahead of forwarded arguments and retains the
provider's prepared command and launch checks.

## Identity and lifetime rules

A discovery choice stores both a display path and the actual provider-owned
selection. The picker returns the original index, so two modes sharing one path
remain distinct. When discovery has no choices, the CLI reports the provider's
warnings before starting a picker or inspection worker. Never reconstruct a launch identity from JSON, sanitized text,
or a display path. Claude uses this to distinguish native default (unset
CLAUDE_CONFIG_DIR, available before directory creation) from an explicit override.

For Antigravity, the requested path determines whether to use the native login
or a file login. Keep that choice when following symlinks. On Linux, compare
the mount as well as the directory before substituting the native path. Bind
mounts can expose different children under the same directory.

Listing and quota inspection count each file-login directory once by device
and inode. Conversation lookup searches every route. It groups matches by
login and the identities of the current and legacy files for the requested
UUID. Revalidation covers aliases, missing conversation files and every
candidate that failed to resolve to a directory, including links to regular
files. A known absence must still hold when lookup returns and again before
handoff.

Inspection sources emit secret-free normalized account/usage updates indexed by
original discovery order. They must poll cancellation and retire all owned child
processes before returning. The picker owns the worker and cancels and joins it
before terminal restoration. A provider without inspection returns `None` and
receives a static configuration picker.

## Usage interpretation

Provider metadata identifies the main subscription bucket. The picker and CLI
usage formatter receive that identity explicitly, so an unfamiliar provider ID
can receive the same quota labels and recommendations without changing a list of
known names. Other buckets retain generic duration labels. With no primary bucket,
usage may still be displayed but the picker does not recommend a configuration
based on subscription headroom. Missing/invalid usage remains unknown.

The CLI and picker share the interpretation of a remaining balance in
`jig_agents_tui::usage`. A count and a percentage can coexist. Only percentages
support headroom comparisons. Providers interpret native reset sentinels before
converting timestamps to whole seconds. A full window with `started: false`
and no reset is displayed as `not started`. A missing reset alone leaves timing
unknown.

Validate the pool and window identities before interpreting individual readings.
Keep independent balances visible when one reading fails. An invalid window
carries `invalid: true`, makes the report partial and disqualifies the home
from automatic selection. The picker skips estimates for that window. A
measured usage of 100% or more still establishes exhaustion.

The picker lives in `jig-agents-tui`, which was published as `jig-codex-tui`
through v0.7.2. Integrations use `select_provider_with_cancellation`, which
accepts provider presentation, optional inspection, and explicit quota semantics.
No new provider-dependent JSON fields are required.

## Adding another provider

Implement the provider interface in its own module and keep its configuration,
authentication, and usage transport there. Register its CLI command and output
adapter, then route homes/launch to the existing shared functions. Update root
command metadata, launcher classification/templates, documentation, and applicable
verification inputs together. Actual Cursor support requires verifying Cursor's
configuration and usage capabilities; this refactor does not assume those details
or add a Cursor command.

The test-only ExampleProvider exercises shared preflight, report dispatch,
selection, cancellation, and dry-run paths. It uses a distinct configuration enum
and a nonexistent executable, proving that dry runs do not spawn. Picker tests
also cover a primary subscription bucket unknown to Claude/Codex and providers
without inspection or recommendation support.

Validate changes with the affected provider/picker tests, the Antigravity, Claude, and
Codex launcher integration tests, and the repository test check using a newly built
`JIG_DEV_BIN=target/debug/jig`. Preserve the existing JSON schemas, forwarded native
arguments, invocation directory, child exit status, and signal cleanup behavior.

## Automatic selection

`jig-agents::selection` owns headless quota assessment and selection, independently
of the TUI. It discovers with `InspectionMode::Headless`, collects indexed
inspection updates with a cooperative deadline, checks every window for
eligibility, and revalidates the original provider-owned choice. Divide weekly and
five-hour balances by hours until each reset. Rank by the lowest rate across
pools adjusted for capacity and recent launches, highest first. Identify weeks by duration
(10,080 minutes) in either slot. Homes without weekly data rank last by their
lowest remaining percentage across all windows.
Providers may mark a discovered choice `auto_excluded` and implement
`is_auto_excluded` for a post-revalidation recheck; excluded candidates skip
headless usage inspection, receive `reason: "excluded"`, and never become eligible
or mark the decision `partial`. Claude sets this from a `.jig-no-auto` marker file
inside a home directory, failing closed with a warning when the marker is non-regular
or its metadata cannot be inspected. Missing or invalid quota is ineligible. Additional model-specific windows are
included conservatively; forwarded agent arguments are not parsed for model or
configuration selection. Claude normalizes `weekly_scoped` rows from `limits[]`
without requiring a model ID, so Fable allowances survive into assessment.

The CLI's `agent_run/automatic.rs` supplies signal supervision and renders
inspection progress on stderr for real launches and human previews. Only dry
runs emit the selection report. Actual launches use the existing transparent handoff. The
selection report is diagnostic data; its paths, names, and indices must never be
resolved into a second launch identity.

The selector discovers once. `selection/inspection.rs` keeps the original
indices across attempts. Providers that support retries implement
`HomeInspection::inspect_selected` and restrict probes to the requested indices.
Emit `Retry::Transient` only for known temporary failures. When a retry repeats
several requests, a permanent failure on any of them vetoes the retry. Claude
reports usage client setup failures per home so interactive selection remains
available. Unsafe Keychain probe cleanup aborts inspection. The default inspector
runs once. If no eligible home exists, only transient failures are retried.
`selection/ranking.rs` computes scores and tie-breakers. The launcher and
`selection/report.rs` consume the same ranked candidates.
`selection/launches.rs` locks only after inspection, atomically records short-lived
reservations and rolls them back if preparation, an executable check or handoff
fails. If rollback also fails, the CLI reports both errors. The pending entry
can affect selection until its five-minute expiry. One signal supervisor covers
automatic selection, progress delivery, preparation and executable checks.
Cancellation releases the reservation before signal redelivery. Dry runs only
read state.
No usage response is cached and no launched session is retried.
