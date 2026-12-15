---
tracker_id: ""
type: epic
title: "Pull Request Lifecycle Orchestration (create, status, sync, merge, open)"
parent: initiative-git-claw
covers: [FR-4, FR-8, FR-13, FR-15]
after: ["epic-universal-runtime-port-isolation"]
assignee: ""
risk: medium
---

# Pull Request Lifecycle Orchestration (create, status, sync, merge, open)

## Description

Brings first-class Pull Request / Merge Request orchestration to `git-claw` (`git claw pr`, with aliases `pull-request` and `mr`) while staying true to zero-bloat principles (no heavy HTTP SDK crates; delegates to authenticated `gh` / `glab` CLIs behind a clean `PrProvider` trait):
1. **`git claw pr create`**: Validates non-spike branch, runs optional `[hooks].pre_pr`, auto-publishes branch to remote, creates PR idempotently (returns existing PR if already open), supports `--title`, `--body`, `--draft`, `--base`, `--web`, `--force`, `--json`.
2. **`git claw pr status`**: Strictly read-only inspection of PR state (`OPEN`/`DRAFT`/`MERGED`/`CLOSED`/`NONE`), review decision, CI checks summary, mergeability, and URL — for the active worktree or all active worktrees (`--all` or invoked from primary root), with `--json`.
3. **`git claw pr sync`**: Checks PR state; when `MERGED`, enforces safety guards (clean working tree + local `HEAD == pr.head_sha` unless `--force`), removes worktree and local branch (`-D` for squash/rebase merges), deletes remote branch if still present (unless `--keep-remote`), releases slot, runs `post_finish`, runs `git pull --ff-only` on `main_branch`, and triggers shell-hook auto-`cd` back to primary repo. Supports `--all` for batch cleanup and `--json`.
4. **`git claw pr merge`**: Merges PR on the forge (`--squash`/`--rebase`/`--merge`) and chains atomically into the same verified teardown, `post_finish`, `main` pull, and auto-`cd`.
5. **`git claw pr open`**: Opens the active or named worktree PR in the browser.

## Done when

1. `PrProvider` abstraction supports GitHub (`gh`) and GitLab (`glab`) auto-detected from remote URL or configured via `[project].pr_provider`, with clean error messages if CLI is missing/unauthenticated.
2. All 5 subcommands (`create`, `status`, `sync`, `merge`, `open`) work with `--json`, contextual worktree inference, spike protection, and safety guards verified by deterministic TDD unit and integration tests using a mock `PrProvider`.
3. `git claw shell-hook` (`bash`, `zsh`, `fish`) intercepts `pr sync` and `pr merge` (including aliases `pull-request`, `mr`) for automatic return `cd` to primary repo when the current worktree is deleted.
4. `README.md`, `CHEATSHEET.md`, `docs/index.html`, and `skills/git-claw/SKILL.md` document the PR workflow accurately with zero emojis.
5. `cargo fmt -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` pass cleanly with zero regressions.
