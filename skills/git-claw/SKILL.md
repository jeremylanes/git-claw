---
name: git-claw
description: Orchestrate isolated Git worktrees, deterministic slots and ports, Docker Compose overrides, per-slot test databases, and Issue-to-Worktree-to-PR lifecycles with git-claw in --json mode. Use whenever developing features, bugfixes, hotfixes, spikes, issues, or PR workflows in a repository managed by git-claw.
---

# git-claw Agent Playbook

Use `git-claw` to isolate every branch in its own physical worktree directory with deterministic slot IDs, collision-free ports, and isolated test databases.

## Core Rules

1. **Never use `git checkout` or `git switch`** in the primary repository for feature, bugfix, hotfix, or spike work.
2. **Always pass `--json`** on lifecycle and inspection commands (`list`, `start`, `issue list`, `issue view`, `issue start`, `publish`, `pr create`, `pr status`, `pr sync`, `pr merge`, `finish`, `spike drop`, `init --yes`) so stdout is machine-parseable.
3. **Never edit the primary repository `.env`** or manually assign ports; read the worktree's generated `.env.worktree` and JSON output.
4. **Always clean up** completed work with `git claw finish <name> --json` (local merge), `git claw pr sync [<name>|--all] --json` / `git claw pr merge <name> --json` (PR workflow), or discard throwaway spikes with `git claw spike drop <name> --json`.

## Standard Workflow

### 1. Inspect Active Worktrees

```bash
git claw list --json
```

Returns:
```json
{
  "worktrees": [
    {
      "slot_id": 1,
      "name": "auth-flow",
      "branch": "feature/auth-flow",
      "path": "/home/dev/.git-claw/worktrees/repo/auth-flow",
      "ports": { "PORT_WEB": 8001 },
      "status": "active"
    }
  ]
}
```

### 2. Initialize Configuration (If `.git-claw.toml` Is Missing)

Interactive prompts hang non-interactive agents, so always pass `--yes` with `--json`:

```bash
git claw init --yes --json
```

### 3. Create an Isolated Worktree

Choose the appropriate branch prefix (`feature`, `bugfix`, `hotfix`, or `spike`):

```bash
git claw feature start <kebab-case-name> --json
```

Returns:
```json
{
  "slot_id": 1,
  "name": "<kebab-case-name>",
  "branch": "feature/<kebab-case-name>",
  "path": "/path/to/worktree",
  "ports": { "PORT_WEB": 8001 },
  "test_database": "test_<repo>_slot_1"
}
```

- Perform all edits inside `path`.
- Use `ports` and `test_database` (`TEST_DATABASE_NAME` / `CLAW_TEST_DB` in `.env.worktree`) for servers and test suites.
- Pass `--isolated` if shared cache symlinks (`.venv`, `node_modules`, `target`) must be skipped.
- Note: `git claw list --json` also includes an optional `"issue_number"` field on worktrees linked to a forge issue, and `git claw cd 42` / `git claw open #42` resolve issue-linked worktrees directly.

### 3b. Issue-to-Worktree Pipeline (`git claw issue` / `issues`)

List open GitHub (`gh`) or GitLab (`glab`) issues (read-only):
```bash
git claw issue list --mine --label bug --limit 20 --json
```

Returns:
```json
{
  "issues": [
    {
      "number": 42,
      "title": "Fix OAuth2 login crash",
      "state": "OPEN",
      "labels": ["bug"],
      "assignees": ["alice"],
      "url": "https://github.com/acme/repo/issues/42"
    }
  ]
}
```

Inspect a single issue (add `--web` to open in browser):
```bash
git claw issue view 42 --json
```

Returns:
```json
{
  "number": 42,
  "title": "Fix OAuth2 login crash",
  "state": "OPEN",
  "labels": ["bug"],
  "assignees": ["alice"],
  "url": "https://github.com/acme/repo/issues/42",
  "body": "Steps to reproduce..."
}
```

Start an isolated worktree directly from an issue (infers `hotfix` / `bugfix` / `feature` from labels, derives `<number>-<slug>`, rejects closed or already-active issues unless `--force`, and persists `issue_number`/`issue_title` on the slot):
```bash
git claw issue start 42 [--type feature|bugfix|hotfix] [--name <slug>] [--isolated] [--force] --json
```

Returns:
```json
{
  "slot_id": 1,
  "name": "42-fix-oauth2-login-crash",
  "branch": "bugfix/42-fix-oauth2-login-crash",
  "path": "/path/to/worktree",
  "ports": { "PORT_WEB": 8001 },
  "test_database": "test_<repo>_slot_1",
  "issue_number": 42,
  "issue_title": "Fix OAuth2 login crash",
  "issue_url": "https://github.com/acme/repo/issues/42",
  "issue_labels": ["bug"],
  "issue_body": "Steps to reproduce..."
}
```

When you later run `git claw pr create <name> --json` on an issue-linked worktree, `git-claw` automatically defaults `--title` to `issue_title` (if omitted) and appends `Closes #<issue_number>` to `--body` without duplicating any existing closing keyword (`Closes`/`Fixes`/`Resolves #<id>`).

### 4. Run Commands With Worktree Environment Injected

```bash
git claw run <kebab-case-name> <command...>
```

Automatically changes into the worktree directory and loads `.env.worktree` variables (`CLAW_SLOT_ID`, `CLAW_WORKTREE_NAME`, `CLAW_WORKTREE_PATH`, `COMPOSE_PROJECT_NAME`, `TEST_DATABASE_NAME`, `CLAW_TEST_DB`, effective ports, `PYENV_VERSION`, `VIRTUAL_ENV`).

### 5. Publish or Open a Pull Request / Merge Request

Push only:
```bash
git claw feature publish <kebab-case-name> --json
```

Or use the integrated PR workflow (`git claw pr`, aliases `pull-request` and `mr`; auto-detects GitHub `gh` or GitLab `glab`, or honors `[project].pr_provider`):

```bash
# Run [hooks].pre_pr, push branch, and idempotently create (or reuse) a PR
git claw pr create <kebab-case-name> --title "Add feature" --body "Details" --json
```

Returns:
```json
{
  "number": 42,
  "url": "https://github.com/acme/repo/pull/42",
  "branch": "feature/<kebab-case-name>",
  "base": "main",
  "state": "OPEN",
  "draft": false,
  "already_existed": false
}
```

Inspect PR status (read-only; single worktree or `--all`):
```bash
git claw pr status --all --json
```

Returns:
```json
{
  "pull_requests": [
    {
      "name": "<kebab-case-name>",
      "branch": "feature/<kebab-case-name>",
      "number": 42,
      "url": "https://github.com/acme/repo/pull/42",
      "state": "OPEN",
      "review_decision": "APPROVED",
      "checks_state": "PASSING",
      "mergeable": "MERGEABLE"
    }
  ]
}
```

Sync merged PRs (removes worktree & squash/rebase-merged branch, releases slot, runs `post_finish`, pulls `main --ff-only`; enforces clean tree and post-merge HEAD SHA guards unless `--force`):
```bash
git claw pr sync --all --json
```

Returns:
```json
{
  "synced": [
    {
      "name": "<kebab-case-name>",
      "branch": "feature/<kebab-case-name>",
      "number": 42,
      "url": "https://github.com/acme/repo/pull/42",
      "slot_id": 1,
      "remote_deleted": true
    }
  ],
  "skipped": [],
  "main_pulled": true,
  "primary_root": "/path/to/repo"
}
```

Or merge on the forge and tear down atomically:
```bash
git claw pr merge <kebab-case-name> --squash --json
```

Returns:
```json
{
  "number": 42,
  "url": "https://github.com/acme/repo/pull/42",
  "name": "<kebab-case-name>",
  "branch": "feature/<kebab-case-name>",
  "target_branch": "main",
  "slot_id": 1,
  "primary_root": "/path/to/repo",
  "remote_deleted": true,
  "main_pulled": true
}
```

Open in browser (by worktree name or PR number):
```bash
git claw pr open <kebab-case-name|number>
```

### 5b. Review Collaborator Pull Requests (`pr list`, `pr checkout`, `pr approve`)

List repository PRs/MRs across all authors (works even with zero local worktrees):
```bash
git claw pr list --state open --limit 30 --json
```

Fetch a collaborator's PR into a fully isolated review worktree (allocates slot, shifted ports, `.env.worktree`, and persists `pr_number` so `git claw cd <number>` resolves directly):
```bash
git claw pr checkout 21 [--name <slug>] [--isolated] [--cd] --json
```

Approve a PR by number (from `main` or anywhere) or from inside the active review worktree:
```bash
git claw pr approve 21 --comment "LGTM" --json
```

Merge a PR by number directly from `main` (merges on forge and pulls `main --ff-only`, emitting `slot_id: null` when no local worktree exists, or tears down the local review worktree if checked out):
```bash
git claw pr merge 21 --squash --json
```

### 6. Local Merge and Clean Up (Without PR)

For `feature`, `bugfix`, or `hotfix` (runs `pre_finish` hooks before merging into `main_branch`):

```bash
git claw finish <kebab-case-name> --json
```

Options:
- `--keep-remote` (`-k`): keep remote branch after merging.
- `--force`: proceed even if `pre_finish` hook fails (only when explicitly requested).

For disposable `spike` experiments (discards branch without merging):

```bash
git claw spike drop <kebab-case-name> --json
```
