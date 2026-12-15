---
title: 'PR create, status, and open workflows with --json support'
type: 'feature'
ticket: 2
created: '2026-12-15'
status: 'done'
route: 'full'
risk: 'medium'
review: 'quick'
---

## Intent

**Problem:** Developers and AI agents working in isolated worktrees need deterministic, scriptable commands to open a PR, check its review/CI/merge status, and open it in the browser without leaving `git-claw`.

**Approach:**
1. Create `src/workflow/pr.rs` (exported via `src/workflow/mod.rs`) with dependency-injected core functions accepting `&dyn PrProvider` (plus default entrypoints resolving `GhProvider` / `GlabProvider` via `detect_forge_kind`).
2. `pr_create_with_provider`:
   - Resolves target worktree (explicit name or inferred from cwd).
   - Rejects `spike/` branches explicitly.
   - Runs `[hooks].pre_pr` (unless skipped/forced on failure via `--force`).
   - Automatically pushes branch to remote (`git_push_upstream`) so commits are always up-to-date before PR creation.
   - Checks `provider.get_pr_status`; if an open/draft PR already exists for the branch, returns `PrCreateSummary { ..., already_existed: true }` cleanly (and opens browser if `--web`).
   - Otherwise calls `provider.create_pr`, returning `PrCreateSummary`.
3. `pr_status_with_provider`:
   - Strictly read-only.
   - If `all` is true OR (`name.is_none()` and cwd is not inside an active worktree): iterates all active non-spike worktrees and collects `PrStatusItem` for each (showing `NONE` if no PR exists).
   - Otherwise inspects the single target worktree.
   - Renders clean human table (`print_pr_status_table`) or `PrStatusListSummary` JSON.
4. `pr_open_with_provider`:
   - Resolves target worktree and delegates to `provider.open_pr`.

## Acceptance Criteria
1. Creating a PR on a `spike/` worktree fails with an explicit error.
2. `pre_pr` hook failure blocks creation unless `--force` is passed.
3. Calling `pr create` when an open PR already exists is idempotent (`already_existed = true`, returns existing URL/number).
4. `pr status` works both inside a single worktree and in `--all` / root dashboard mode without mutating git or worktree state.
5. Structured `--json` summaries serialize cleanly via `serde_json`.
