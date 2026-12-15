# Contributing to git-claw

Thank you for contributing to `git-claw`. This document covers repository architecture, development standards, local verification, and Pull Request guidelines.

---

## Reporting Bugs & Proposing Features

- **Bug reports**: Open an issue with your OS, shell (`bash`/`zsh`/`fish`), `git-claw --version`, relevant `.git-claw.toml` (secrets redacted), and minimal reproduction steps.
- **Feature proposals**: Open an issue describing the problem and proposed CLI surface before writing code so we can align on ergonomics and scope.

---

## Prerequisites

- **Rust** stable toolchain (`rustfmt` and `clippy` included)
- **Git** `2.20+`
- **Optional (for full integration test coverage)**:
  - `python3` (Python runtime shim tests)
  - `bash` and `fish` (live shell-hook tests)
  - `gh` or `glab` (manual end-to-end forge testing)

---

## Repository Layout

```text
src/
  core/       Pure domain logic (config schema, slot allocation, port math, SemVer, Conventional Commits)
  infra/      OS and external CLI adapters (git, worktree, fd-lock, registry, docker, env files, hooks, pr, runtime shim)
  workflow/   End-to-end orchestration workflows
  cli/        Clap argument definitions and human / --json presentation
tests/        Isolated integration and end-to-end test suites using temporary repositories
skills/       AI coding agent playbook (skills/git-claw/SKILL.md)
docs/         Visual HTML cheatsheet deployed to GitHub Pages
```

---

## Engineering Standards

- **Strict TDD**: Write a failing unit or integration test reproducing the bug or specifying the feature before implementing production code.
- **Minimal dependencies**: Do not add new Cargo crates when the standard library or system CLIs (`git`, `gh`, `glab`) solve the problem cleanly.
- **Zero-touch target repos**: `git-claw` must adapt to managed repositories without requiring modifications to user projects.
- **Explicit error handling**: Return typed, actionable errors rather than failing silently.
- **Public API documentation**: Document every new or modified public module, type, trait, and function with Rustdoc (`///`) and at least one runnable `/// # Examples` block. Set `long_about = None` on Clap `Parser`/`Subcommand` types carrying `# Examples` so `--help` never leaks doctests.
- **Cross-platform shell portability**: Any Bash code in `src/workflow/shell.rs` or `tests/test_shell_hook.rs` must stay compatible with **macOS Bash 3.2** (avoid Bash 4+ syntax and `case` inside `$(...)`).
- **No emojis**: Keep source code, comments, Rustdocs, and documentation emoji-free.
- **Documentation parity**: Update `CHEATSHEET.md`, `docs/index.html`, and `skills/git-claw/SKILL.md` whenever CLI flags, config keys, or JSON schemas change.

---

## Local Verification

CI runs these checks on both Linux and macOS. Run all three locally before opening a Pull Request:

```bash
cargo fmt -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

All unit tests, integration tests, and doc-tests must pass with zero warnings.

---

## Commits & Pull Requests

1. Fork the repository and create a focused branch from `main`.
2. Follow **Conventional Commits** (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `ci:`, `chore:`; use `!` or `BREAKING CHANGE:` for breaking changes). Commit prefixes drive automated SemVer bumps and `CHANGELOG.md` generation.
3. Keep Pull Requests small, focused on one concern, and linked to any related issue.

---

## License

By contributing to `git-claw`, you agree that your contributions are licensed under **GPL-2.0-only**. See [LICENSE](LICENSE) for full terms.
