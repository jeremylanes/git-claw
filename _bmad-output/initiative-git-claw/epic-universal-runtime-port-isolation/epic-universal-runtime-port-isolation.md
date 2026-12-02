---
tracker_id: ""
type: epic
title: "Universal Framework Port Isolation, Auto-Env Shell Activation & Python Runtime Shim"
parent: initiative-git-claw
covers: [FR-2, FR-3, FR-8, FR-10]
after: ["epic-adoption-and-repo-polish"]
assignee: ""
risk: medium
---

# Universal Framework Port Isolation, Auto-Env Shell Activation & Python Runtime Shim

## Description

Solves a real-world failure mode discovered on non-Docker monorepo projects (e.g., Django `backend/src/manage.py` launched via `backend/bin/up` running `python manage.py runserver`):
1. `git claw init` and zero-config `start` failed to infer default ports and runtime environments when no `docker-compose.yml` or explicit `.env` `PORT=` existed, or when files lived in monorepo subdirectories (`backend/`, `frontend/`).
2. Shell hooks (`bash`, `zsh`, `fish`) did not auto-load `.env.worktree` when entering a worktree or subdirectory (`settings/backend`), leaving `PORT`, `CLAW_SLOT_ID`, `TEST_DATABASE_NAME`, and `PYENV_VERSION` unset during direct command execution (`bin/up`).
3. Frameworks like Django (`python manage.py runserver`) hardcode default port `8000` and ignore `$PORT`, causing `Error: That port is already in use.` even when `PORT=8001` is set.

## Done when

1. `git claw init` and zero-config `start` infer framework default ports (`manage.py` -> `8000`, `bin/*` `${PORT:-XXXX}`, `package.json`/`vite.config.*`/`bin/rails`) and monorepo environments (`backend/.python-version`, `backend/uv.lock`, etc.) without modifying the target project.
2. `git-claw` maintains a non-invasive Python runtime shim (`~/.git-claw/runtime/python/sitecustomize.py`) that makes `python manage.py runserver` automatically bind `CLAW_DEFAULT_PORT` / `PORT` inside active slots while preserving explicit user CLI port overrides and `StatReloader`.
3. `git claw shell-hook` (`bash`, `zsh`, `fish`) automatically loads the nearest ancestor `.env.worktree` on shell startup and directory changes, prepends `CLAW_PYTHONPATH` safely, and restores/unsets variables cleanly when leaving a worktree.
4. All unit, integration, doc-tests, `cargo fmt -- --check`, and `cargo clippy --all-targets --all-features -- -D warnings` pass.
