<p align="center">
  <img src="assets/logo.svg" alt="git-claw logo" width="128" height="128" />
</p>

# git-claw

> Deterministic Git worktree orchestrator for parallel human and AI agent development.

[![Crates.io](https://img.shields.io/crates/v/git-claw?style=flat-square&color=orange)](https://crates.io/crates/git-claw)
[![CI Status](https://img.shields.io/github/actions/workflow/status/jeremylanes/git-claw/ci.yml?branch=main&style=flat-square)](https://github.com/jeremylanes/git-claw/actions)
[![License: GPL-2.0-only](https://img.shields.io/badge/License-GPL--2.0--only-blue?style=flat-square)](LICENSE)
[![Visual Cheatsheet](https://img.shields.io/badge/Docs-Visual_Cheatsheet-blueviolet?style=flat-square)](https://jeremylanes.github.io/git-claw/)

Running multiple branches or AI coding agents side-by-side with raw `git worktree` breaks down fast: servers fight over the same ports, Docker Compose collides on `container_name`, parallel test runs clobber shared test databases, and untracked configs disappear.

`git-claw` solves this with lock-protected sequential slots (`1, 2, 3...`), deterministic port offsets, Docker Compose overrides, per-slot test DB isolation, automatic shell environment loading, and built-in Pull Request orchestration.

**Documentation:** [Interactive Visual Cheatsheet](https://jeremylanes.github.io/git-claw/) | [Markdown Cheatsheet](CHEATSHEET.md) | [AI Agent Skill](skills/git-claw/SKILL.md) | [Contributing](CONTRIBUTING.md)

---

## Highlights

- **Deterministic Slots & Ports**: Assigns the lowest free slot (`1, 2, 3...`) under `fd-lock` and shifts application ports as `Base Port + Slot ID`, with automatic framework detection (Django, Vite, Rails, Node) and a non-invasive Python `sitecustomize.py` shim for `manage.py runserver`.
- **Docker Compose & Test DB Isolation**: Generates `docker-compose.override.yml` (`container_name: !reset`, shared external networks, `scale: 0` on shared services) and injects per-slot `TEST_DATABASE_NAME` / `CLAW_TEST_DB` (`test_<db>_slot_<id>`).
- **Zero-Friction Shell & Toolchains**: `git claw shell-hook` (`bash`, `zsh`, `fish`) auto-loads `.env.worktree` on directory entry, restores cleanly on exit, and auto-propagates `pyenv`, `uv`/`.venv`, `.nvmrc`, and `.envrc`.
- **Full PR / MR Lifecycle (`git claw pr`)**: Create, inspect, sync, merge, and open GitHub (`gh`) or GitLab (`glab`) PRs with squash-safe cleanup, dirty/unpushed-commit safety guards, `post_finish` hooks, and `git pull --ff-only` on `main`.
- **Built for AI Coding Agents**: Structured `--json` output across lifecycle, inspection, and PR commands, plus a ready-to-use agent skill in [skills/git-claw/SKILL.md](skills/git-claw/SKILL.md).
- **Auto-GC & Automated Releases**: Reclaims orphaned slots automatically and supports Conventional Commit releases via `git claw tag`.

---

## Installation

### Prebuilt Binaries (Linux, macOS, Windows — No Rust Required)

Download the archive for your platform from [GitHub Releases](https://github.com/jeremylanes/git-claw/releases), verify `SHA256SUMS.txt`, and place `git-claw` on your `PATH`:

```bash
VERSION=v0.8.0
curl -LO "https://github.com/jeremylanes/git-claw/releases/download/${VERSION}/git-claw-${VERSION}-x86_64-unknown-linux-musl.tar.gz"
curl -LO "https://github.com/jeremylanes/git-claw/releases/download/${VERSION}/SHA256SUMS.txt"
sha256sum --ignore-missing -c SHA256SUMS.txt
tar -xzf "git-claw-${VERSION}-x86_64-unknown-linux-musl.tar.gz"
sudo install -m 0755 git-claw /usr/local/bin/git-claw
```

Available targets: `x86_64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`.

### Via Cargo

```bash
cargo binstall git-claw   # Prebuilt binary via cargo-binstall
cargo install git-claw    # Build from crates.io
```

Git exposes `git-claw` natively as `git claw`:

```bash
git claw --help
```

---

## Quickstart

```bash
# 1. Inspect repo and generate .git-claw.toml (interactive; pass -y to accept defaults)
git claw init

# 2. Enable automatic .env.worktree loading and auto-cd (bash, zsh, or fish)
eval "$(git claw shell-hook bash)"   # fish: git claw shell-hook fish | source

# 3. Start an isolated worktree (stays on main by default; pass --cd to enter it)
git claw feature start auth-flow --cd

# 4. Inspect active slots, paths, and shifted ports
git claw list

# 5. Open a PR, check status, and clean up + pull main once merged
git claw pr create --draft
git claw pr status --all
git claw pr sync

# Or complete locally without a PR (merge into main, clean up, reclaim slot)
git claw finish auth-flow
```

---

## Configuration (`.git-claw.toml`)

Works out of the box with zero configuration (`worktree_root` defaults to `~/.git-claw/worktrees/<repo_name>`). Global defaults in `~/.git-claw/config.toml` merge cleanly with per-repo `.git-claw.toml`:

```toml
[project]
main_branch = "main"
remote = "origin"
pr_provider = "github"                 # Optional override: "github" or "gitlab"

[ports]
APP_PORT = 8000                        # Shifted per slot: 8001, 8002, ...

[files]
copy = [".env"]                        # Copied with shifted ports & TEST_DATABASE_NAME

[docker]
compose_file = "docker-compose.yml"
network = "my_app_network"
shared_services = ["postgres", "redis"]

[environment]
type = "pyenv"                         # "pyenv", "uv", or "venv"
name = "my-env"
copy_files = [".python-version"]

[hooks]
post_start = "bin/up"
pre_pr = "cargo clippy"
pre_finish = "cargo test"
post_finish = "bin/down"
```

---

## AI Coding Agents

Pass `--json` on `list`, `start`, `publish`, `pr create|status|sync|merge`, `finish`, `spike drop`, and `init --yes` for pure machine-readable output.

Drop [skills/git-claw/SKILL.md](skills/git-claw/SKILL.md) into your agent setup, or add this block to `AGENTS.md` / `CLAUDE.md`:

```markdown
## Parallel Worktrees (git-claw)
- Never run `git checkout` or `git switch` in the primary repository for feature/bugfix work.
- Inspect slots: `git claw list --json`.
- Create an isolated worktree: `git claw feature start <kebab-name> --json`.
- Work strictly inside the returned `path` using its allocated `ports` and `test_database`.
- Open/sync PRs: `git claw pr create <kebab-name> --json` and `git claw pr sync <kebab-name> --json`.
- Local finish or discard: `git claw finish <kebab-name> --json` or `git claw spike drop <kebab-name> --json`.
```

---

## Documentation & Community

- **Full CLI, Docker, Shell Hook & JSON Reference**: [CHEATSHEET.md](CHEATSHEET.md) | [Visual HTML Cheatsheet](https://jeremylanes.github.io/git-claw/)
- **AI Agent Playbook**: [skills/git-claw/SKILL.md](skills/git-claw/SKILL.md)
- **Contributing Guide**: [CONTRIBUTING.md](CONTRIBUTING.md)
- **Release History**: [CHANGELOG.md](CHANGELOG.md)
- **Multiplexer Companion**: Auto-opens worktrees inside [Herdr](https://github.com/jeremylanes/herdr) when `HERDR_ENV=1` (`CLAW_DISABLE_HERDR=1` to opt out).

---

## License

GPL-2.0-only (GNU General Public License v2.0) — identical to the upstream [Git](https://github.com/git/git/blob/master/COPYING) project license. See [LICENSE](LICENSE) for details.
