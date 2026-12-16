---
tracker_id: ""
type: epic
title: "Issue-to-Worktree-to-PR Pipeline (list, view, start & auto Closes #id)"
parent: initiative-git-claw
covers: [FR-3, FR-8, FR-13, FR-15]
after: ["epic-pr-workflow"]
assignee: ""
risk: low
---

# Issue-to-Worktree-to-PR Pipeline

## Description

Connects GitHub (`gh`) and GitLab (`glab`) issues directly into `git-claw`'s isolated worktree and PR lifecycle without turning `git-claw` into a bloated issue tracker:
1. **`git claw issue list [--mine] [--label <l>] [--limit <n>] [--remote <r>] [--json]`**: Read-only listing of open issues.
2. **`git claw issue view <number> [--remote <r>] [--web] [--json]`**: Inspect full issue details (or open in browser).
3. **`git claw issue start <number> [--type feature|bugfix|hotfix] [--name <slug>] [--isolated] [--cd] [--remote <r>] [--json]`**: Fetches the issue, infers branch type from labels (`bug` -> `bugfix`, `hotfix`/`critical` -> `hotfix`, else `feature`), derives a clean kebab-case worktree slug (`<num>-<slug>`), starts an isolated worktree, persists `issue_number` & `issue_title` on `SlotRecord`, supports `--cd` via `shell-hook`, and returns full slot + issue JSON.
4. **Automatic `Closes #<number>` in `git claw pr create`**: When creating a PR from an issue-linked worktree, automatically links `Closes #<number>` in the PR body (without duplicating existing closing keywords) and defaults title from `issue_title` when omitted.

## Done when

1. `PrProvider` (or shared `IssueProvider` on `GhProvider`/`GlabProvider`) supports listing, viewing, and opening issues for GitHub and GitLab with pure JSON parsers and zero new Cargo crates.
2. `SlotRecord` persists optional `issue_number` and `issue_title` backward-compatibly; `git claw cd` / `open` resolve issue numbers (`42` or `#42`) cleanly; `git claw pr create` auto-injects `Closes #<number>`.
3. `git claw shell-hook` (`bash`, `zsh`, `fish`) supports `issue start <num> --cd` cleanly (macOS Bash 3.2 compatible).
4. `CHEATSHEET.md`, `docs/index.html`, `skills/git-claw/SKILL.md`, and `README.md` are synced with zero emojis.
5. `cargo fmt -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` pass cleanly.
