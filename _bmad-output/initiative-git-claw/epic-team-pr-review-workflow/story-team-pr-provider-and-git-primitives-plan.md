---
title: 'Extend PrProvider, Git PR ref fetch, and SlotRecord pr_number metadata'
type: 'feature'
ticket: 1
created: '2026-12-16'
status: 'done'
route: 'full'
risk: 'low'
review: 'quick'
---

## Intent

**Problem:** `PrProvider` only looks up PRs by local worktree branch name; it cannot list all repository PRs, fetch a collaborator's PR by number, or approve a PR.

**Approach:**
1. Extend `SlotRecord` in `src/infra/registry.rs` with `#[serde(default, skip_serializing_if = "Option::is_none")] pub pr_number: Option<u64>` and `SlotRegistry::find_by_pr(&self, pr_number: u64)`.
2. Extend `PrStatus` in `src/infra/pr.rs` with `title: String` and `author: String` (parsed null-safely from `gh` `title` + `author.login` and `glab` `title` + `author.username`).
3. Add `PrListFilter<'a> { state: &'a str, limit: u32 }` and extend `PrProvider` with:
   - `list_prs(&self, repo_root: &Path, filter: &PrListFilter<'_>) -> Result<Vec<PrStatus>, PrError>`
   - `get_pr_by_number(&self, repo_root: &Path, number: u64) -> Result<PrStatus, PrError>`
   - `approve_pr(&self, repo_root: &Path, number: u64, comment: Option<&str>) -> Result<(), PrError>`
   - `open_pr_by_number(&self, repo_root: &Path, number: u64) -> Result<(), PrError>`
   - (Update `MergePrRequest` or add `merge_pr_by_number` so merging works by PR number or branch cleanly!)
4. Implement all methods cleanly on `GhProvider` and `GlabProvider` (zero new Cargo deps).
5. Add `git_fetch_pr_ref(repo_root: &Path, remote: &str, refspec: &str) -> Result<(), GitError>` and `create_worktree_from_existing_branch(repo_root: &Path, worktree_path: &Path, branch_name: &str) -> Result<(), WorktreeError>` (attaching a worktree to an already-fetched branch without `-b`!).

## Acceptance Criteria
1. `parse_gh_pr_view_json`, `parse_gh_pr_list_json`, `parse_glab_mr_view_json`, and `parse_glab_mr_list_json` extract `title` and `author` safely including explicit JSON `null`.
2. `SlotRecord.pr_number` is backward-compatible with existing `slots.json`.
3. `git_fetch_pr_ref` and `create_worktree_from_existing_branch` work cleanly in isolated temporary repositories.
4. Zero new Cargo dependencies.
