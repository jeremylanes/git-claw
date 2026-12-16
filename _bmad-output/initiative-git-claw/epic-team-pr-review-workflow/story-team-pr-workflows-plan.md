---
title: 'Implement pr list, pr checkout, pr approve, and number-targeted pr merge/open'
type: 'feature'
ticket: 2
created: '2026-12-16'
status: 'done'
route: 'full'
risk: 'medium'
review: 'quick'
---

## Intent

**Problem:** Maintainers reviewing a collaborator's PR from `main` cannot list open repository PRs, spin up an isolated review worktree for a PR number, approve it, or merge it from `git claw pr`.

**Approach:**
1. Add serializable output types in `src/cli/output.rs`: `PrListItem`, `PrListSummary`, `PrCheckoutSummary`, `PrApproveSummary`, plus `print_pr_list_table` (and make `PrMergeSummary.slot_id: Option<u32>` so remote-only merges without a local worktree serialize cleanly!).
2. Implement in `src/workflow/pr.rs`:
   - `pr_list_with_provider` / `pr_list`: lists repo PRs (`--state open|closed|merged|all`, `--limit`, `--json`).
   - `pr_checkout_with_provider` / `pr_checkout`: fetches PR `#<num>` metadata, rejects duplicate active worktree for that PR/branch, fetches PR ref (`pull/<num>/head:<branch>` on GitHub or `merge-requests/<num>/head:<branch>` on GitLab; falls back gracefully to `git fetch <remote> <head_branch>:<branch>` if needed), allocates a slot under advisory lock, creates an isolated worktree with full port/env/Docker/cache setup, records `pr_number: Some(num)` on `SlotRecord`, and returns `PrCheckoutSummary`.
   - `pr_approve_with_provider` / `pr_approve`: accepts PR number (`21` or `#21`) OR worktree name (or inferred from cwd), approves via `provider.approve_pr`, and returns `PrApproveSummary`.
   - Update `pr_merge_with_provider` and `pr_open_with_provider`: when `options.name` parses as a PR number (`21` or `#21`):
     - If an active local worktree matches `pr_number == Some(num)` or that PR's branch -> run full local safety guard + merge + local teardown + `main` pull!
     - Otherwise -> merge/open directly by PR number on the forge (and on merge, run `git pull --ff-only` on `main` cleanly!).
3. Update `src/workflow/nav.rs` (`resolve_target_worktree_path`) to also fall back to `registry.find_by_pr(num)` when input is `<num>` or `#<num>` (after exact name, branch, and `find_by_issue`).

## Acceptance Criteria
1. `pr list` lists all repository PRs even when 0 local worktrees exist.
2. `pr checkout 21` creates a full isolated worktree with slot, shifted ports, `.env.worktree`, and `pr_number = Some(21)`.
3. `pr approve 21` approves directly from `main` without a local worktree, and `pr approve` inside a worktree approves its PR.
4. `pr merge 21 --squash` works both with a local review worktree (cleaning it up) and from `main` with no local worktree (merging + pulling `main`).
5. `pr open 21` opens PR `#21` directly from `main`.
