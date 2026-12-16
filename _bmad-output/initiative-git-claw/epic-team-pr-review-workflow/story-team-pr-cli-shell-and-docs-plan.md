---
title: 'CLI wiring, shell-hook pr checkout --cd, and documentation sync'
type: 'feature'
ticket: 3
created: '2026-12-16'
status: 'done'
route: 'full'
risk: 'low'
review: 'quick'
---

## Intent

**Problem:** Users need `git claw pr list`, `git claw pr checkout <num> [--cd]`, `git claw pr approve [<num|name>]`, and updated shell hooks and docs.

**Approach:**
1. Wire `PrAction::List`, `PrAction::Checkout`, and `PrAction::Approve` into `src/cli/args.rs` and `src/main.rs` (keeping `long_about = None` so `--help` never leaks doctests).
2. Update `src/workflow/shell.rs` (`generate_posix_hook` and `generate_fish_hook`) so `{pr|pull-request|mr} checkout <num> [--name ...] --cd` navigates automatically into the newly created review worktree (macOS Bash 3.2 safe!).
3. Sync `CHEATSHEET.md`, `docs/index.html`, and `skills/git-claw/SKILL.md` (keeping `README.md` concise at ~58 lines), with zero emojis and balanced HTML.

## Acceptance Criteria
1. `git-claw pr --help` and `list/checkout/approve --help` emit clean help without leaked doctests.
2. Live Bash and Fish tests verify `git claw pr checkout 21 --cd` enters the review worktree automatically.
3. All docs match `src/cli/args.rs` verbatim, HTML is balanced, and 0 emojis exist.
4. `cargo fmt -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` pass cleanly.
