---
title: 'Issue workflows (list, view, start) and automatic Closes #id in pr create'
type: 'feature'
ticket: 2
created: '2026-12-15'
status: 'done'
route: 'full'
risk: 'medium'
review: 'quick'
---

## Intent

**Problem:** Starting work on a GitHub/GitLab issue requires manually inspecting it, inventing a branch name, creating a worktree, and remembering to write `Closes #<id>` when opening the PR.

**Approach:**
1. Create `src/workflow/issue.rs` (exported from `src/workflow/mod.rs`) with `issue_list_with_provider`/`issue_list`, `issue_view_with_provider`/`issue_view`, and `issue_start_with_provider`/`issue_start`.
2. `issue_start_with_provider`:
   - Fetches issue via `IssueProvider::get_issue`.
   - Rejects already-closed issues? Or warns cleanly — actually refusing closed issues unless `--force` or checking `state` clearly is great! Wait: simplest safe behavior: if issue state is `CLOSED` (case-insensitive), return explicit error (or allow if `--force` — keeping flags minimal: check if a worktree for that issue already exists -> return explicit error naming the existing worktree!).
   - Resolves `BranchType` (explicit `--type` override or `infer_branch_type_from_labels`) and leaf name (explicit `--name` override or `slugify_issue_title`).
   - Calls `start_worktree_summary` to create the isolated worktree with slots/ports/env/Docker override.
   - Persists `issue_number = Some(issue.number)` and `issue_title = Some(issue.title)` onto the newly allocated `SlotRecord` under the advisory lock!
   - Emits clean human confirmation or `IssueStartSummary` JSON containing both worktree (`slot_id`, `name`, `branch`, `path`, `ports`, `test_database`) and issue (`issue_number`, `issue_title`, `issue_url`, `issue_labels`, `issue_body`).
3. Update `src/workflow/nav.rs` (`resolve_worktree_path`):
   - After exact name/branch match, if input is `<digits>` or `#<digits>`, match `slot.issue_number == Some(num)` so `git claw cd 42`, `git claw open 42`, and `git claw issue start 42 --cd` work cleanly.
4. Update `src/workflow/pr.rs` (`pr_create_with_provider`):
   - When `slot.issue_number` is `Some(num)`:
     - Auto-append `Closes #<num>` to PR body unless body already contains a closing reference to `#<num>` (`closes #N`, `fixes #N`, `resolves #N`, case-insensitive).
     - When `options.title` is `None`, default PR title to `slot.issue_title` (so `gh pr create` / `glab mr create` receives both a clean title and `Closes #<num>` body without interactive prompts!).
   - Add `#[serde(skip_serializing_if = "Option::is_none")] pub issue_number: Option<u64>` to `WorktreeListItem` in `src/cli/output.rs` (preserving 100% compatibility when `None`).

## Acceptance Criteria
1. `issue list` and `issue view` work in human and `--json` modes without mutating repository state.
2. `issue start 42` creates a worktree with inferred branch type & slug, persists `issue_number`/`issue_title` on `SlotRecord`, rejects duplicate active worktree for the same issue, and emits full `--json`.
3. `git claw cd 42` / `git claw cd #42` resolves to the issue worktree path.
4. `git claw pr create` on an issue-linked worktree automatically injects `Closes #42` (without duplicating if user already wrote `Fixes #42`) and defaults title from `issue_title`.
