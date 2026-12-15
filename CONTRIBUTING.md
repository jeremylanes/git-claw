# Contributing to git-claw

Thank you for your interest in contributing to `git-claw`. This guide covers project architecture, coding standards, testing expectations, and the Pull Request workflow.

---

## Ways to Contribute

- **Bug reports**: Open an issue with your OS, shell (`bash`/`zsh`/`fish`), `git-claw --version`, `.git-claw.toml` (with secrets redacted), and exact reproduction steps.
- **Feature proposals**: Open an issue describing the workflow problem first so we can agree on CLI ergonomics before implementation.
- **Pull Requests**: Bug fixes, framework/forge support, shell-hook improvements, tests, and documentation refinements.

---

## Prerequisites

- **Rust** (stable toolchain with `rustfmt` and `clippy`)
- **Git** (`2.20+` recommended for modern worktree support)
- **Optional (for full test coverage)**:
  - `python3` (runs live Python runtime shim tests)
  - `bash` and `fish` (runs live shell-hook integration tests)
  - `gh` or `glab` (for manual end-to-end PR/MR testing against GitHub or GitLab)

---

## Architecture

`git-claw` keeps a strict layered separation with minimal external dependencies:

```text
src/
  core/       Pure domain logic (config schema, slot allocation, port math, SemVer, Conventional Commits)
  infra/      OS and external CLI adapters (git, worktree, fd-lock, registry, docker, env files, hooks, pr, runtime shim)
  workflow/   Atomic user-facing workflows (init, start, finish, publish, pr, list, run, nav, spike, tag, shell, completion)
  cli/        Clap argument parsing and human / --json output formatting
tests/        Isolated integration and end-to-end suites using temporary repositories
skills/       AI coding agent playbook (skills/git-claw/SKILL.md)
docs/         Static HTML cheatsheet deployed to GitHub Pages
```

### Design Principles

- **Minimal dependencies**: Avoid adding new Cargo crates when stdlib or existing CLI tools (`git`, `gh`, `glab`) suffice cleanly.
- **One clear way**: Keep CLI commands, flags, and config keys consistent and predictable; avoid redundant aliases or hidden magic.
- **Explicit error handling**: Surface actionable errors instead of failing silently.
- **Zero-touch target repos**: `git-claw` must adapt to projects without requiring invasive edits to the repositories it manages.
- **No emojis**: Keep source code, comments, Rustdocs, and documentation emoji-free.

---

## Development Workflow

1. **Create an isolated branch/worktree** (you can dogfood `git-claw` itself):
   ```bash
   git claw feature start my-change
   # or: git claw bugfix start fix-edge-case
   ```
2. **Follow strict TDD**:
   - Write a failing unit or integration test reproducing the bug or specifying the new behavior first.
   - Run `cargo test` to observe the failure.
   - Implement the minimal, cleanest code needed to make all tests pass.
3. **Document public APIs**:
   - Every new or modified public module, struct, enum, trait, or function must include Rustdoc (`///`) comments with at least one runnable `/// # Examples` block.
   - If you add `# Examples` to a Clap `Parser`/`Subcommand` type, set `long_about = None` so `git-claw --help` does not leak Rust doctest code (enforced by `tests/test_cli.rs`).
4. **Maintain cross-platform shell compatibility**:
   - Any Bash code in `src/workflow/shell.rs` or `tests/test_shell_hook.rs` must stay compatible with **macOS Bash 3.2** (avoid Bash 4+ features and `case` inside `$(...)`).
5. **Keep documentation in sync**:
   - When adding or changing CLI flags, JSON schemas, or `.git-claw.toml` fields, update `README.md`, `CHEATSHEET.md`, `docs/index.html`, and `skills/git-claw/SKILL.md`.

---

## Local Verification Checklist

Run all three checks before opening a Pull Request (CI runs them on Linux and macOS):

```bash
cargo fmt -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

All unit tests, integration tests, and doc-tests must pass with zero warnings.

---

## Commits & Pull Requests

`git-claw` uses **Conventional Commits** (`git claw tag` relies on commit prefixes to compute SemVer bumps and generate `CHANGELOG.md`):

- `feat(scope): ...` — new user-facing capability (minor bump)
- `fix(scope): ...` — bug fix (patch bump)
- `docs: ...` — documentation only
- `refactor(scope): ...` — internal restructuring without behavior change
- `test(scope): ...` — test additions or fixes
- `ci: ...` / `chore: ...` — CI, build, or maintenance tasks
- Append `!` (e.g. `feat(cli)!: ...`) or a `BREAKING CHANGE:` footer for breaking changes (major bump)

Open your PR cleanly once checks pass:

```bash
git claw pr create --title "feat(scope): short summary"
```

After merge:

```bash
git claw pr sync
```

---

## License

By contributing to `git-claw`, you agree that your contributions will be licensed under the **GPL-2.0-only** license. See [LICENSE](LICENSE) for full terms.
