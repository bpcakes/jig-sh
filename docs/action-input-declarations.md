# Action input declarations

Contract epoch 8 lets each action declare which repository source can affect its
result: `inputs_policy` covers path coverage and `source_state` covers whether Git
placement is an input. The [public contract](public-contract.md#action-input-declarations)
defines the values and validation rules.

Jig no longer records target freshness. Earlier runtimes derived a
`target_freshness` identity from these declarations and wrote it into every check
receipt; checks now record no receipts, and every check run executes its targets.
The declarations remain validated contract fields that inspection reports, but
they do not change what a check runs or records. Run records that carry
`target_freshness` remain readable, and current readers ignore it.

Omitted policies mean `inputs_policy = "whole_repository"` and
`source_state = "git"`. Generated checks keep these conservative defaults,
including Cargo formatters. Declare `exhaustive` only after auditing the entire
input and dependency closure. Declare `worktree` only for commands whose results
depend on working files without depending on HEAD, branch, history, index state
or a Git comparison. Both assertions remain the repository owner's
responsibility. Native checks keep Git and prepared comparison authority and
reject `worktree`.

The separate `inputs` list contains repository-relative path patterns.
`jig check --affected BASE` uses those patterns to select targets when matching
files change. See [affected selection](public-contract.md#repository-catalog-and-check-plans).

## Inspection

Catalog inspection exposes the declared policies. Use the opt-in agent
projection to see the effective input and source-state policies, whether each
value was defaulted, and its authored-model provenance:

```sh
scripts/jig --json info target api:test --projection agent-v1
```

Epoch-8 targets report `mode: "target_freshness_v1"`; older contracts
report `mode: "legacy_global"` with conservative effective defaults and no
invented or stale policy provenance. Non-default values are never described as
defaulted, even if their stored provenance is inconsistent. The standard
projection remains unchanged for compatibility. A `freshness_policy` record
describes configuration only and never says that a target is currently fresh.

`jig status --freshness-timeout-ms`, which bounded the gate and evidence
inspections removed with `jig work`, was removed as well.
