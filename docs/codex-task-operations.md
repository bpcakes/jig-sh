# Retiring scheduled Jig tasks

Jig has retired the entire `loop` command family, including scheduled Codex tasks and the PR manager. A scheduler invoking `jig loop dispatch` after upgrading receives a usage error (exit 2). The same applies to manual ticks, status, run, show, and attempt or occurrence maintenance.

## Before upgrading a scheduler host

1. Locate the actual dispatcher for each checkout with `[loop]` or `[[loop.workflows]]` in `.jig.toml`. Check cron, systemd services and timers, launchd agents, CI schedules and any scripts they invoke. The dispatch schedule lived outside Jig and may run on another machine.
2. Disable or migrate that trigger and let any in-flight worker finish. Keep the previous runtime available on hosts that still need to run or inspect loops. Jig 0.9.4 supports the old commands.
3. From each owning checkout, use the previous binary's `jig loop status --json` to list occurrences and worktree paths. Use `jig loop show OCCURRENCE_ID --json` to capture evidence you need. Preserve ambiguous or unfinished results before scheduling the same work in a replacement system.
4. Use `git worktree list --porcelain` to find retained checkouts. In each, inspect `git status --short --untracked-files=all` and `git log -1`. Give needed detached commits a branch and save uncommitted or ignored files separately before removing a worktree.

## After upgrading

The new runtime accepts legacy loop configuration so other commands keep working. Update and re-adoption preserve those settings. Operators can remove the table after retiring all callers.

Occurrence history and evidence remain under `jig/loop/` in each worktree's Git metadata directory (`git rev-parse --absolute-git-dir`). Branch leases can also exist under `jig/loop/` in the common Git directory. Preserve the checkout-local `.agent/runtime/loop/` and `.agent/.cache/loop/` directories alongside that metadata. Retained task and PR worktrees can live under `.agent/runtime/loop/worktrees/` and contain the only copy of worker changes. The upgrade performs no cleanup of these paths.
