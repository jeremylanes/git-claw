---
title: 'Config, Git helpers, and Forge PrProvider abstraction (GitHub gh & GitLab glab)'
type: 'feature'
ticket: 1
created: '2026-12-15'
status: 'done'
route: 'full'
risk: 'low'
review: 'quick'
---

## Intent

**Problem:** `git-claw` has no forge abstraction or Git inspection helpers for Pull Requests / Merge Requests. Adding heavy HTTP crates would bloat binary size and build time and require separate token management.

**Approach:**
1. Extend `src/core/config.rs`:
   - `ProjectConfig.pr_provider: Option<String>` (`"github"` or `"gitlab"`, merged in `Config::merge_with`).
   - `HooksConfig.pre_pr: Option<String>` (merged in `Config::merge_with`).
2. Extend `src/infra/git.rs`:
   - `git_remote_url(repo_root, remote) -> Result<String, GitError>`
   - `git_is_worktree_dirty(worktree_path) -> Result<bool, GitError>`
   - `git_head_oid(dir) -> Result<String, GitError>`
   - `git_delete_branch_force(repo_root, branch) -> Result<(), GitError>`
   - `git_pull_ff_only(repo_root, remote, branch) -> Result<(), GitError>`
3. Extend `src/infra/hook.rs`:
   - `run_pre_pr_hook_with_output(command, worktree_path, env_vars, force, quiet_stdout) -> Result<(), HookError>` (same policy as `run_pre_finish_hook_with_output`: blocks unless `force` is true).
4. Create `src/infra/pr.rs` (exported via `src/infra/mod.rs`) with `ForgeKind`, `PrState` (`Open`, `Draft`, `Merged`, `Closed`), `ReviewDecision`, `ChecksState`, `MergeableState`, `MergeStrategy` (`Merge`, `Squash`, `Rebase`), `PrInfo`, `PrStatus`, `CreatePrRequest`, `MergePrRequest`, `PrProvider` trait, `detect_forge_kind(remote_url, override_provider)`, `GhProvider`, and `GlabProvider`, plus pure JSON parser helpers (`parse_gh_pr_view_json`, `parse_glab_mr_view_json`) tested thoroughly in unit tests!

## Acceptance Criteria
1. `detect_forge_kind` identifies GitHub (`github.com` SSH/HTTPS) and GitLab (`gitlab` SSH/HTTPS) and honors explicit `pr_provider` override cleanly.
2. `parse_gh_pr_view_json` and `parse_glab_mr_view_json` parse OPEN, DRAFT, MERGED, CLOSED states, review decisions, checks rollups, mergeability, head commit SHA, number, and URL deterministically.
3. All new git helpers (`git_remote_url`, `git_is_worktree_dirty`, `git_head_oid`, `git_delete_branch_force`, `git_pull_ff_only`) work reliably in isolated test repos.
4. Zero new external crates added to `Cargo.toml`.
5. All public items carry Rustdoc + `# Examples` doc-tests.
