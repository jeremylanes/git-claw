---
title: 'PR sync and merge workflows with safety guards, teardown, and main pull'
type: 'feature'
ticket: 3
created: '2026-12-15'
status: 'done'
route: 'full'
risk: 'medium'
review: 'quick'
---

## Intent

**Problem:** Once a PR is reviewed and merged on GitHub/GitLab (often via Squash or Rebase merge), cleaning up the worktree, removing local/remote branches, releasing the slot, running `post_finish` teardown (e.g. Docker `bin/down`), returning to `main`, and pulling `main` requires 6+ manual commands and breaks with standard `git branch -d`.

**Approach:**
1. Add shared helper `cleanup_merged_worktree(...)` in `src/workflow/pr.rs`:
   - Safety guard 1 (unless `force`): abort if `git_is_worktree_dirty(&wt_path)` is true.
   - Safety guard 2 (unless `force`): if `pr.head_sha` is non-empty and `git_head_oid(&wt_path)` differs from `pr.head_sha`, abort explicitly warning that local commits exist after the merged PR HEAD.
   - Remove worktree directory (`remove_worktree`), delete local branch with `git_delete_branch_force` (squash/rebase-safe), delete remote branch if still present and `!keep_remote` (skipping gracefully if already auto-deleted by forge), release slot in `SlotRegistry` under advisory lock, write `/tmp/.git_claw_target_cd` with primary repo root, and run `post_finish` hook in primary repo root.
2. `pr_sync_with_provider`:
   - Supports single worktree (named or inferred from cwd) OR `--all` (or omitted name from primary repo root).
   - For each target worktree: queries `provider.get_pr_status`:
     - `Merged`: runs `cleanup_merged_worktree` and records in `synced`.
     - `Open` / `Draft` / `Closed` / `None`: leaves untouched and records reason in `skipped` (warning explicitly on `Closed` unmerged PRs!).
   - If at least one worktree was synced: runs `git_pull_ff_only(&toplevel, &remote, config.main_branch())`; if main cannot fast-forward or is dirty, emits a clear warning (`main_pulled = false`) without undoing the worktree cleanup.
3. `pr_merge_with_provider`:
   - Resolves target non-spike worktree, enforces clean working tree guard (unless `force`), merges PR via `provider.merge_pr` (`--squash` / `--rebase` / `--merge`), runs `cleanup_merged_worktree` (bypassing post-merge SHA check since merge just succeeded on current HEAD), and runs `git_pull_ff_only` on `main_branch`.

## Acceptance Criteria
1. `pr sync` on a `MERGED` squash-merged PR removes worktree, deletes local branch, deletes remote branch (or skips cleanly if already deleted), frees slot, runs `post_finish`, pulls `main` with `--ff-only`, and writes `/tmp/.git_claw_target_cd`.
2. `pr sync` refuses to delete a `MERGED` worktree with uncommitted files or extra post-merge commits unless `--force` is passed.
3. `pr sync` leaves `OPEN`, `DRAFT`, `CLOSED` (unmerged), and no-PR worktrees completely untouched.
4. `pr sync --all` cleans all merged worktrees in one batch, preserves open ones, and pulls `main` once.
5. `pr merge` merges on the provider and executes the full atomic cleanup + `main` pull.
