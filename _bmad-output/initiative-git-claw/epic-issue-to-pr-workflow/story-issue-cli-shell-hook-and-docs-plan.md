---
title: 'CLI wiring, shell-hook issue start --cd support, and docs sync'
type: 'feature'
ticket: 3
created: '2026-12-15'
status: 'done'
route: 'full'
risk: 'low'
review: 'quick'
---

## Intent

**Problem:** Users need clean CLI ergonomics (`git claw issue list|view|start`, alias `issues`), shell auto-`cd` on `git claw issue start <num> --cd`, and updated documentation across all reference files and AI agent skill instructions.

**Approach:**
1. Wire `Commands::Issue` (`#[command(alias = "issues")]`) and `IssueAction` (`List`, `View`, `Start`) in `src/cli/args.rs`, `src/cli/mod.rs`, and `src/main.rs` (with `long_about = None` so `--help` never leaks Rust doctests).
2. Add serializable output types in `src/cli/output.rs`: `IssueListItem`, `IssueListSummary`, `IssueViewSummary`, `IssueStartSummary`, plus `print_issue_list_table` and `print_issue_view`.
3. Update `src/workflow/shell.rs` (`generate_posix_hook` and `generate_fish_hook`) so `issue start <num> --cd` (and `issues start <num> --cd`) navigates into the newly created worktree cleanly (compatible with macOS Bash 3.2, Zsh, and Fish!).
4. Update `CHEATSHEET.md`, `docs/index.html`, `skills/git-claw/SKILL.md`, and a single concise line in `README.md` (keeping `README.md` ultra-lightweight!) with zero emojis and balanced HTML.

## Acceptance Criteria
1. `git-claw issue --help` and subcommands have clean help output (zero leaked doctests).
2. Live Bash and Fish tests verify `git claw issue start 42 --cd` enters the created worktree automatically.
3. All docs match `src/cli/args.rs`, HTML is balanced, and 0 emojis exist.
4. `cargo fmt -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` pass completely.
