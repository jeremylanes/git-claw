---
title: 'Monorepo environment scanning and framework default port inference'
type: 'feature'
ticket: 1
created: '2026-12-02'
status: 'done'
route: 'full'
risk: 'low'
review: 'quick'
---

## Intent

**Problem:** Projects without `docker-compose.yml` or an explicit `PORT=` line in `.env` (such as Django monorepos with `backend/src/manage.py`, `backend/.python-version`, `backend/bin/up`) produce an empty `[ports]` and empty `[environment]` in `.git-claw.toml`, causing parallel worktrees to collide on default port 8000.

**Approach:**
1. Add `pub fn scan_framework_ports(root: &Path) -> BTreeMap<String, u16>` in `src/workflow/init.rs`:
   - Walk up to depth 3 (skipping `.git`, `target`, `node_modules`, `.venv`, `vendor`, hidden dirs).
   - Detect `manage.py` -> insert `PORT = 8000` (if no `PORT` / `APP_PORT` / `WEB_PORT` / `DJANGO_PORT` already exists).
   - Scan executable/shell scripts under `bin/` or `<subdir>/bin/` for `${PORT:-<digits>}` or `${APP_PORT:-<digits>}` defaults.
   - Detect `vite.config.*` -> `VITE_PORT = 5173`; `bin/rails` or `package.json` (when no `PORT` exists yet) -> `PORT = 3000`.
2. Extend `scan_environment(root: &Path)` to check common monorepo subdirectories (`backend`, `api`, `server`, `app`, `web`, `frontend`) when repo root lacks `.python-version` / `uv.lock` / `.venv` / `.nvmrc` / `.node-version`, recording relative paths (e.g. `backend/.python-version`).
3. In `src/workflow/start.rs`: when `config.ports` is empty, automatically fall back to `scan_framework_ports(&repo_root)` so even existing `.git-claw.toml` files without `[ports]` (or zero-config repos) get deterministic shifted ports per slot.

## Acceptance Criteria
1. `git claw init -y` in a Django monorepo (`backend/src/manage.py`, `backend/.python-version`, no Compose, no `PORT=` in `.env`) detects `PORT = 8000` and `pyenv` environment from `backend/.python-version`.
2. Starting a worktree in a repo whose `.git-claw.toml` has no `[ports]` section automatically infers `PORT = 8000` -> Slot 1 receives `PORT=8001`, Slot 2 receives `PORT=8002`.
3. Existing explicit `[ports]` in `.git-claw.toml` or `.env` are never overwritten by framework defaults.
4. All tests pass under TDD (`cargo test`, `clippy -D warnings`, `cargo fmt --check`).
