---
title: 'Prevent phantom .venv creation on pyenv projects or missing cache dirs'
type: 'bugfix'
ticket: 4
created: '2026-12-02'
status: 'done'
route: 'full'
risk: 'low'
review: 'quick'
---

## Intent

**Problem:** Projects using `pyenv` (`.python-version`) alongside `uv.lock` (without any `.venv` directory) had `backend/.venv` automatically added to `[cache] directories` by `scan_environment`, and `link_shared_cache_directories` created an empty `.venv` folder in the primary repo and symlinked it into every worktree, producing untracked `.venv` files in `git status`.

**Approach:**
1. In `src/workflow/init.rs` (`scan_environment`), only add `.venv` or `<subdir>/.venv` to `cache_dir` when that `.venv` directory actually exists on disk (`is_dir()`), never from `uv.lock` alone.
2. In `src/infra/fs.rs` (`link_shared_cache_directories`), skip any configured cache directory that does not exist in the primary repository instead of fabricating empty directories and untracked symlinks.

## Acceptance Criteria
1. `pyenv` + `uv.lock` without `.venv` detects `pyenv` and emits empty `cache.directories`.
2. `link_shared_cache_directories` skips missing primary directories without creating them in `repo_root` or `worktree_path`.
3. Projects that actually have `.venv/` on disk continue to share `.venv` as expected.
4. All tests, `cargo clippy`, and `cargo fmt -- --check` pass.
