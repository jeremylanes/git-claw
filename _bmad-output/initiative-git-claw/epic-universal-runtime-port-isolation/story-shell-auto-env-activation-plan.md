---
title: 'Automatic .env.worktree shell activation in bash, zsh, and fish hooks'
type: 'feature'
ticket: 3
created: '2026-12-02'
status: 'done'
route: 'full'
risk: 'medium'
review: 'quick'
---

## Intent

**Problem:** Developers running `bin/up`, `pytest`, or `python manage.py runserver` directly inside a worktree or subdirectory (e.g. `~/.git-claw/worktrees/det-tech/settings/backend`) do not have `.env.worktree` exported in their interactive shell (`fish`, `bash`, `zsh`).

**Approach:**
1. Enhance `generate_posix_hook()` (Bash/Zsh) and `generate_fish_hook()` (Fish) in `src/workflow/shell.rs` with `_claw_auto_env`:
   - Walks upward from `$PWD` to find the nearest `.env.worktree`.
   - When entering a worktree (or opening a new shell already inside one):
     - Unloads any previously auto-exported keys from another worktree.
     - Reads non-comment `KEY=VALUE` lines from `.env.worktree`, exports each key, and records exported names in `_CLAW_ACTIVE_VARS`.
     - If `CLAW_PYTHONPATH` is set, saves `_CLAW_PREV_PYTHONPATH` (if not already saved) and prepends `CLAW_PYTHONPATH` to `PYTHONPATH` cleanly.
   - When leaving a worktree (no ancestor `.env.worktree`):
     - Unsets all tracked `_CLAW_ACTIVE_VARS` and restores `PYTHONPATH` to `_CLAW_PREV_PYTHONPATH` (or unsets it if previously unset).
   - Hook triggers automatically on directory change:
     - Fish: `function _claw_auto_env --on-variable PWD` + immediate call `_claw_auto_env` on load.
     - Zsh: `add-zsh-hook chpwd _claw_auto_env` (or `chpwd_functions+=(_claw_auto_env)`) + immediate call.
     - Bash: append `_claw_auto_env` to `PROMPT_COMMAND` safely + immediate call.
2. Update `README.md`, `CHEATSHEET.md`, and `docs/index.html` to document automatic `.env.worktree` activation and non-invasive Django/Python runtime port shimming (zero emojis).

## Acceptance Criteria
1. Fish integration test (`tests/test_shell_hook.rs`): sourcing `git claw shell-hook fish` and `cd`ing into `<worktree>/backend` automatically exports `CLAW_SLOT_ID`, `PORT`, `CLAW_DEFAULT_PORT`, and prepends `CLAW_PYTHONPATH` to `PYTHONPATH`; `cd`ing out unsets them and restores prior `PYTHONPATH`.
2. Bash integration test (`tests/test_shell_hook.rs`): sourcing `git claw shell-hook bash`, entering `<worktree>/backend`, and invoking `_claw_auto_env` (via `PROMPT_COMMAND`) exports variables and restores cleanly on exit.
3. Existing `cd`, `start --cd`, `finish`, and `spike drop` shell hook tests remain 100% green.
4. All tests, `clippy -D warnings`, and `cargo fmt -- --check` pass.
