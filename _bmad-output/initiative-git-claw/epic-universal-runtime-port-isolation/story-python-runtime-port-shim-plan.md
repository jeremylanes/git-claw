---
title: 'Non-invasive Python/Django runtime port shim and CLAW_DEFAULT_PORT injection'
type: 'feature'
ticket: 2
created: '2026-12-02'
status: 'done'
route: 'full'
risk: 'medium'
review: 'quick'
---

## Intent

**Problem:** Even when `PORT=8001` is exported in the environment, `python manage.py runserver` (used by `bin/up` in Django projects) ignores `$PORT` and hardcodes `Command.default_port = "8000"`, crashing with `Error: That port is already in use.`.

**Approach:**
1. Create `src/infra/runtime.rs` exposing `ensure_python_runtime_shim() -> Result<PathBuf, std::io::Error>` (writing `~/.git-claw/runtime/python/sitecustomize.py`, honoring `GIT_CLAW_HOME` env var for isolated testing).
2. `sitecustomize.py` (pure Python stdlib, zero emojis):
   - Chains to any pre-existing `sitecustomize` module on `sys.path`.
   - Activates only when `CLAW_SLOT_ID` and (`CLAW_DEFAULT_PORT` or `PORT`) are set in `os.environ` and `"runserver"` is in `sys.argv`.
   - Installs a lightweight `sys.meta_path` hook that intercepts `django.core.management.commands.runserver` and `django.contrib.staticfiles.management.commands.runserver` after module execution and sets `Command.default_port = str(port)`.
   - Never mutates `sys.argv`, works cleanly with Django's `StatReloader`, and respects any explicit port passed on CLI (e.g. `manage.py runserver 9000`).
3. In `src/infra/env_file.rs` (`write_env_worktree`) and `src/workflow/start.rs`:
   - Determine primary shifted port (`PORT`, `APP_PORT`, `PORT_WEB`, or first shifted non-shared port) and emit `CLAW_DEFAULT_PORT=<port>`, `PORT=<port>` (if `PORT` not already emitted), and `CLAW_PYTHONPATH=<shim_dir>`.
4. In `src/workflow/run.rs`: when spawning commands with `.env.worktree` variables, prepend `CLAW_PYTHONPATH` to `PYTHONPATH` cleanly without discarding existing `PYTHONPATH`.

## Acceptance Criteria
1. `ensure_python_runtime_shim()` creates a valid Python `sitecustomize.py` under `<GIT_CLAW_HOME or ~/.git-claw>/runtime/python/`.
2. Running a real `python3` subprocess with `PYTHONPATH=<shim_dir>`, `CLAW_SLOT_ID=1`, `CLAW_DEFAULT_PORT=8001` and `runserver` in `sys.argv` patches a mock `django.core.management.commands.runserver.Command.default_port` to `"8001"`.
3. When `CLAW_SLOT_ID` is unset, `sitecustomize.py` leaves `Command.default_port` untouched (`"8000"`).
4. `.env.worktree` contains `CLAW_DEFAULT_PORT`, `PORT`, and `CLAW_PYTHONPATH`, and `git claw run` prepends `CLAW_PYTHONPATH` to `PYTHONPATH`.
5. All unit, integration, doc-tests, `clippy`, and `fmt` checks pass.
