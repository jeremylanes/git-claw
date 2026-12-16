<p align="center">
  <img src="assets/logo.svg" alt="git-claw logo" width="128" height="128" />
</p>

# git-claw

> Deterministic Git worktree orchestrator for parallel human and AI agent development.

[![Crates.io](https://img.shields.io/crates/v/git-claw?style=flat-square&color=orange)](https://crates.io/crates/git-claw)
[![CI Status](https://img.shields.io/github/actions/workflow/status/jeremylanes/git-claw/ci.yml?branch=main&style=flat-square)](https://github.com/jeremylanes/git-claw/actions)
[![License: GPL-2.0-only](https://img.shields.io/badge/License-GPL--2.0--only-blue?style=flat-square)](LICENSE)
[![Visual Cheatsheet](https://img.shields.io/badge/Docs-Visual_Cheatsheet-blueviolet?style=flat-square)](https://jeremylanes.github.io/git-claw/)

Raw `git worktree` isolates source files, not runtime environments. Run two or three branches or AI coding agents side-by-side and servers collide on ports, Docker Compose breaks on fixed container names, and parallel test suites clobber shared test databases.

`git-claw` eliminates these collisions through deterministic slot allocation (`1, 2, 3...`), automatic port offsets, Docker Compose overrides, per-slot test database isolation, shell environment activation, and full Pull Request lifecycle orchestration.

---

## Key Capabilities

- **Deterministic Slots & Ports**: Advisory-locked sequential slots (`fd-lock`), shifted ports (`Base Port + Slot ID`), automatic framework inference (Django, Vite, Rails, Node), and a non-invasive Python `sitecustomize.py` shim for `manage.py runserver`.
- **Docker Compose & Test DB Isolation**: Generates `docker-compose.override.yml` (`container_name: !reset`, shared external networks, `scale: 0` on shared services) and injects per-slot `TEST_DATABASE_NAME` / `CLAW_TEST_DB`.
- **Shell & Toolchain Integration**: Native `bash`, `zsh`, and `fish` hooks auto-load `.env.worktree` on directory entry, restore cleanly on exit, and propagate `pyenv`, `uv`/`.venv`, `.nvmrc`, and `.envrc`.
- **Issue-to-PR Orchestration**: List, view, and start worktrees from GitHub (`gh`) or GitLab (`glab`) issues, then create (auto-linking `Closes #<id>`), inspect, sync, merge, and open PRs with squash-safe cleanup and fast-forward `main` pulls.
- **AI Agent Ready**: Structured `--json` output across inspection, issue, lifecycle, and PR commands, paired with a ready-to-use agent skill.
- **Zero-Touch Ergonomics**: Works out of the box with zero configuration, integrates with [Herdr](https://github.com/jeremylanes/herdr), auto-reclaims orphaned slots, and automates Conventional Commit releases.

---

## Installation

Download a prebuilt archive (Linux GNU/musl, macOS Apple Silicon/Intel, Windows — no Rust required) from [GitHub Releases](https://github.com/jeremylanes/git-claw/releases), or install with Cargo:

```bash
cargo binstall git-claw   # Prebuilt binary
cargo install git-claw    # Build from crates.io
```

Once installed, Git exposes the binary natively as `git claw`.

---

## Documentation

| Resource | Purpose |
|---|---|
| [Interactive Visual Cheatsheet](https://jeremylanes.github.io/git-claw/) | Visual reference for all commands, configuration, Docker, shell hooks, and PR workflows |
| [CHEATSHEET.md](CHEATSHEET.md) | Complete offline Markdown reference and command table |
| [skills/git-claw/SKILL.md](skills/git-claw/SKILL.md) | Playbook and `--json` contract for AI coding agents |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Architecture, development setup, testing standards, and PR guidelines |
| [CHANGELOG.md](CHANGELOG.md) | Release history |

---

## License

GPL-2.0-only (GNU General Public License v2.0) — identical to the upstream [Git](https://github.com/git/git/blob/master/COPYING) project license. See [LICENSE](LICENSE) for details.
