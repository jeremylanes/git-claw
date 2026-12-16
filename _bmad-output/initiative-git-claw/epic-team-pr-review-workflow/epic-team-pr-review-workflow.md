---
tracker_id: ""
type: epic
title: "Collaborator PR Review Workflow (pr list, checkout, approve & merge by number)"
parent: initiative-git-claw
covers: [FR-3, FR-8, FR-13, FR-15]
after: ["epic-issue-to-pr-workflow"]
assignee: ""
risk: medium
---

# Collaborator PR Review Workflow

## Description

Extends `git claw pr` to support reviewing, testing, approving, and merging teammates' Pull Requests / Merge Requests even when no local worktree exists yet:
1. **`git claw pr list [--state open|closed|merged|all] [--limit <n>] [--remote <r>] [--json]`**: Lists repository PRs/MRs across all authors.
2. **`git claw pr checkout <number> [--name <slug>] [--isolated] [--cd] [--remote <r>] [--json]`**: Fetches the PR/MR ref (`pull/<n>/head` on GitHub, `merge-requests/<n>/head` on GitLab) into a fully isolated worktree (slot, shifted ports, `.env.worktree`, Docker override, test DB) and records `pr_number` on `SlotRecord`.
3. **`git claw pr approve [<target>] [--comment <msg>] [--remote <r>] [--json]`**: Approves a PR by number (`21` or `#21`) or from the active/named worktree.
4. **Number-targeted `pr merge` & `pr open`**: Allows `git claw pr merge <number>` and `git claw pr open <number>` directly from `main` without a local worktree (merging on the forge and pulling `main --ff-only`, or cleaning up the local worktree if one exists).

## Done when

1. `PrProvider` supports `list_prs`, `get_pr_by_number`, `approve_pr`, and `merge_pr_by_number` on both `GhProvider` and `GlabProvider`, with zero new Cargo crates.
2. `pr list`, `pr checkout`, `pr approve`, and number-targeted `pr merge`/`pr open` work cleanly in human and `--json` modes, with full TDD unit and integration coverage.
3. `git claw shell-hook` (`bash`, `zsh`, `fish`) supports `pr checkout <num> --cd` (macOS Bash 3.2 compatible) and `git claw cd` / `open` resolve `pr_number` cleanly.
4. `CHEATSHEET.md`, `docs/index.html`, and `skills/git-claw/SKILL.md` are synced with zero emojis (`README.md` stays concise).
5. `cargo fmt -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` pass cleanly.
