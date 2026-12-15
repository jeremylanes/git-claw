---
title: 'CLI wiring, shell-hook auto-cd integration, and documentation sync'
type: 'feature'
ticket: 4
created: '2026-12-15'
status: 'done'
route: 'full'
risk: 'low'
review: 'quick'
---

## Intent

**Problem:** Users need seamless CLI ergonomics (`git claw pr create|status|sync|merge|open` + aliases `pull-request`, `mr`), automatic return `cd` to `main` when `pr sync` or `pr merge` deletes the current worktree, and accurate documentation across all reference files and AI agent skill instructions.

**Approach:**
1. Wire `Commands::Pr` (`#[command(alias = "pull-request", alias = "mr")]`) and `PrAction` (`Create`, `Status`, `Sync`, `Merge`, `Open`) into `src/cli/args.rs` and `src/main.rs` (keeping `long_about = None` / clean `--help` verified by `test_help_does_not_leak_doctests`).
2. Add serializable output types in `src/cli/output.rs`: `PrCreateSummary`, `PrStatusItem`, `PrStatusListSummary`, `PrSyncedItem`, `PrSkippedItem`, `PrSyncSummary`, `PrMergeSummary`, plus `print_pr_status_table`.
3. Update `src/workflow/shell.rs` (`generate_posix_hook` and `generate_fish_hook`) so `pr sync`, `pr merge`, `pull-request sync`, `pull-request merge`, `mr sync`, `mr merge` trigger the same auto-`cd` back to primary repository root as `finish` and `spike drop` when `$PWD` is deleted (and `_claw_auto_env` automatically unloads `.env.worktree`).
4. Update `README.md`, `CHEATSHEET.md`, `docs/index.html`, and `skills/git-claw/SKILL.md` with full `git claw pr` reference, `--json` schemas, `[hooks].pre_pr`, and `[project].pr_provider` (zero emojis!).

## Acceptance Criteria
1. `git-claw pr --help` and all subcommand help outputs are clean (zero leaked doctests).
2. Live Bash and Fish integration tests verify `git claw pr sync` and `git claw pr merge` auto-`cd` back to the primary repository root when the worktree folder is removed.
3. All documentation files (`README.md`, `CHEATSHEET.md`, `docs/index.html`, `skills/git-claw/SKILL.md`) match `src/cli/args.rs` and `src/core/config.rs` verbatim with zero emojis and balanced HTML.
4. `cargo fmt -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` pass with zero failures.
