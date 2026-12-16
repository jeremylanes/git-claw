# git-claw Cheatsheet

> Practical guide to orchestrating isolated Git Worktrees for concurrent human and AI agent workflows.

---

## Index

- [About & Core Concepts](#about--core-concepts)
- [Setup & Installation](#setup--installation)
- [Getting Started](#getting-started)
- [Features](#features)
- [Issues (Issue-to-Worktree-to-PR)](#issues-issue-to-worktree-to-pr)
- [Pull Requests & Merge Requests](#pull-requests--merge-requests)
- [Bugfixes & Hotfixes](#bugfixes--hotfixes)
- [Spikes (Disposable POCs)](#spikes-disposable-pocs)
- [Docker, Test DBs & Environments](#docker-test-dbs--environments)
- [Workspace, Inspection & AI Agents](#workspace-inspection--ai-agents)
- [Releases (SemVer & Changelog)](#releases-semver--changelog)
- [Commands Quick Reference](#commands-quick-reference)

---

## About & Core Concepts

Unlike traditional Git workflows that swap branches in-place inside one directory (`git checkout`), `git-claw` allocates an isolated physical workspace (worktree) per branch:

```text
[Main Repository] (main)
   |-- ~/.git-claw/worktrees/<repo>/auth-jwt     (feature/auth-jwt)     -> Slot 1 (PORT_WEB: 8001)
   |-- ~/.git-claw/worktrees/<repo>/fix-session  (bugfix/fix-session)   -> Slot 2 (PORT_WEB: 8002)
   +-- ~/.git-claw/worktrees/<repo>/poc-redis    (spike/poc-redis)      -> Slot 3 (PORT_WEB: 8003)
```

- **Deterministic Slot IDs**: Sequential numeric slots (`1, 2, 3...`) allocated under advisory locks.
- **Collision-Free Port Offsets**: `Effective Port = Base Port + Slot ID` (shared client service ports preserved).
- **Per-Slot Test DB Isolation**: `TEST_DATABASE_NAME` and `CLAW_TEST_DB` (`test_<db>_slot_<id>`) injected automatically.
- **Environment Injection**: Generates `.env.worktree` and propagates `pyenv`, `uv`/`.venv`, `.nvmrc`, `.node-version`, `.envrc`.
- **Docker Compose Interop**: Generates `docker-compose.override.yml` with `container_name: !reset` and `shared_services` scaling.
- **Shared Build Caches**: Symlinks `node_modules`, `target`, `.venv` (opt out with `--isolated`).
- **Auto-Healing GC**: Reclaims slots when worktree directories are deleted manually.

---

## Setup & Installation

### Prebuilt Binaries & Cargo

| Method | Command / Source |
|---|---|
| **GitHub Releases** | Download target archive + `SHA256SUMS.txt` from [Releases](https://github.com/jeremylanes/git-claw/releases) |
| **cargo-binstall** | `cargo binstall git-claw` |
| **Crates.io** | `cargo install git-claw` |
| **From Source** | `cargo install --path .` |

### Shell Integration (`shell-hook`)

Enable auto-cd navigation (`--cd` on `start` including `issue start` / `issues start`, automatic return to `main` on `finish`, `spike drop`, `pr sync`, and `pr merge` including aliases `pull-request` / `mr`, plus `claw cd` by name, branch, or issue number `42` / `#42`) and automatic `.env.worktree` activation (exporting slot ports, `CLAW_DEFAULT_PORT`, and `CLAW_PYTHONPATH` on directory entry, and restoring on exit — including zero-config Django `runserver` port adaptation):

| Shell | Setup Command |
|---|---|
| **Bash** | `eval "$(git claw shell-hook bash)"` |
| **Zsh** | `eval "$(git claw shell-hook zsh)"` |
| **Fish** | `git claw shell-hook fish \| source` |

### Shell Auto-Completion

| Shell | Setup Command |
|---|---|
| **Fish** | `mkdir -p ~/.config/fish/completions && git claw completion fish > ~/.config/fish/completions/git-claw.fish` |
| **Bash** | `mkdir -p ~/.local/share/bash-completion/completions && git claw completion bash > ~/.local/share/bash-completion/completions/git-claw` |
| **Zsh** | `mkdir -p ~/.zfunc && git claw completion zsh > ~/.zfunc/_git-claw` |

---

## Getting Started

### Zero-Config Start

```bash
git claw feature start my-first-feature
```

### Guided Configuration (`git claw init`)

`git claw init` scans `.env` files, `docker-compose.yml`, `.python-version`, `uv.lock`, `.venv`, `.nvmrc`, and `.node-version`:

| Action | Details | Command |
|---|---|---|
| **Interactive Init** | Guards existing `.git-claw.toml`, prompts `main_branch`, confirms before writing | `git claw init` |
| **Non-Interactive** | Overwrites/writes `.git-claw.toml` with detected defaults without prompting | `git claw init --yes` |
| **Agent JSON Init** | Emits JSON config summary (requires `--yes`) | `git claw init --yes --json` |

---

## Features

```text
(main) ---> git claw feature start oauth ---> [Worktree feature/oauth]
                                                       |
                                             (Develop & Test in isolation)
                                                       |
(main) <--- git claw finish oauth <--------------------+
```

### Start a new feature

| Action | Description | Command |
|---|---|---|
| **Start feature** | Creates worktree in `worktree_root`, allocates Slot ID, writes `.env.worktree` | `git claw feature start auth-flow` |
| **Start & enter** | Creates worktree and navigates shell into it (`shell-hook` enabled) | `git claw feature start auth-flow --cd` |
| **Start isolated** | Skips shared cache directory symlinking | `git claw feature start auth-flow --isolated` |
| **Start (JSON)** | Returns `{ slot_id, name, branch, path, ports, test_database }` | `git claw feature start auth-flow --json` |

### Work inside a feature

| Action | Description | Command |
|---|---|---|
| **Open in editor** | Opens worktree in `$EDITOR`, `$VISUAL`, or `code` | `git claw open auth-flow` |
| **Run command** | Runs command inside worktree with `.env.worktree` injected | `git claw run auth-flow npm test` |
| **Navigate directory** | Changes shell directory into the worktree (or `main`) | `git claw cd auth-flow` |

### Publish a feature

| Action | Description | Command |
|---|---|---|
| **Publish by name** | Pushes `feature/auth-flow` with upstream tracking | `git claw feature publish auth-flow` |
| **Auto-infer publish** | Infers worktree when run inside the worktree directory | `git claw feature publish` |
| **Top-level shorthand** | Publishes any worktree type without repeating type | `git claw publish auth-flow` |
| **Custom remote / JSON** | Push to specific remote and emit `{ name, branch, remote }` | `git claw feature publish auth-flow --remote upstream --json` |

### Finish up a feature

| Action | Description | Command |
|---|---|---|
| **Finish feature** | Runs `pre_finish` hook, merges into `main_branch`, deletes local & remote branch, frees Slot ID | `git claw finish auth-flow` |
| **Keep remote branch** | Preserves remote branch while cleaning up locally | `git claw finish auth-flow --keep-remote` |
| **Force finish** | Continues merge even if `pre_finish` hook exits non-zero | `git claw finish auth-flow --force` |
| **Finish (JSON)** | Emits `{ name, branch, target_branch, slot_id, primary_root, remote_deleted }` | `git claw finish auth-flow --json` |

---

## Issues (Issue-to-Worktree-to-PR)

Connects GitHub (`gh`) and GitLab (`glab`) issues directly into isolated `git-claw` worktrees and Pull Requests. Alias: `git claw issues`.

| Action | Description | Command |
|---|---|---|
| **List open issues** | Read-only list of open issues with optional assignee, label, and limit filters | `git claw issue list [--mine] [-l\|--label bug] [--limit 30] [--remote <r>] [--json]` |
| **View issue details** | Displays title, state, labels, assignees, URL, and body (or opens in browser with `--web`) | `git claw issue view <number> [--web] [--remote <r>] [--json]` |
| **Start issue worktree** | Infers branch type from labels (`hotfix`/`critical`/`security`/`urgent`/`sev0`/`sev1` -> `hotfix`, `bug`/`defect`/`fix`/`type:bug`/`kind/bug` -> `bugfix`, else `feature`), derives `<num>-<slug>`, persists `issue_number`/`issue_title` on the slot, and rejects closed or duplicate active issues unless `--force` | `git claw issue start <number> [-t\|--type feature\|bugfix\|hotfix] [--name <slug>] [--isolated] [--cd] [--force] [--remote <r>] [--json]` |
| **Navigate by issue ID** | `cd` and `open` resolve active worktrees by issue number (`42` or `#42`) as well as worktree name or branch | `git claw cd 42` / `git claw open #42` |

When creating a Pull Request from an issue-linked worktree, `git claw pr create` automatically defaults the PR title to `issue_title` (when `--title` is omitted) and appends `Closes #<number>` to the PR body unless a closing keyword (`closes`, `fixes`, `resolves`) for that issue is already present.

---

## Pull Requests & Merge Requests

Delegates to authenticated `gh` (GitHub) or `glab` (GitLab) CLIs auto-detected from remote URL or set via `[project].pr_provider = "github" | "gitlab"`. Aliases: `git claw pull-request`, `git claw mr`.

| Action | Description | Command |
|---|---|---|
| **List repo PRs** | Lists Pull Requests / Merge Requests across all authors (works with 0 local worktrees) | `git claw pr list [--state open\|closed\|merged\|all] [--limit 30] [--remote <r>] [--json]` |
| **Checkout PR to review** | Fetches PR/MR ref into a fully isolated review worktree (slot, shifted ports, `.env.worktree`, `pr_number`) | `git claw pr checkout <number> [--name <slug>] [--isolated] [--cd] [--remote <r>] [--json]` |
| **Approve PR** | Approves a PR/MR by number (`21` or `#21`) or from the active/named worktree | `git claw pr approve [<num\|name>] [-c\|--comment "LGTM"] [--remote <r>] [--json]` |
| **Create PR (idempotent)** | Runs `[hooks].pre_pr`, auto-pushes branch, creates or reuses open PR (auto-links `Closes #<id>` and defaults title on issue-linked worktrees) | `git claw pr create [--draft] [-t "Title"] [-b "Body"] [--base main] [--web]` |
| **Inspect PR status** | Read-only PR state, review decision, CI checks, mergeability, and URL | `git claw pr status` / `git claw pr status --all` |
| **Sync merged PR** | Verifies clean tree and HEAD SHA, removes worktree/branch, frees slot, runs `post_finish`, pulls `main --ff-only` | `git claw pr sync` / `git claw pr sync --all [-k\|--keep-remote] [--force]` |
| **Merge PR & cleanup** | Merges on forge by worktree name or PR number (`21` / `#21`), cleaning up local worktree if present and pulling `main` | `git claw pr merge [<num\|name>] [--squash\|--rebase\|--merge] [-k\|--keep-remote] [--force]` |
| **Open in browser** | Opens the active/named worktree PR/MR or a PR number (`21` / `#21`) in the web browser | `git claw pr open [<num\|name>]` |
| **Machine-readable JSON** | Emits single-document JSON for `list`, `checkout`, `approve`, `create`, `status`, `sync`, and `merge` | `git claw pr list --json` |

---

## Bugfixes & Hotfixes

| Action | Description | Command |
|---|---|---|
| **Start bugfix** | Creates worktree for `bugfix/login-error` | `git claw bugfix start login-error` |
| **Publish bugfix** | Pushes `bugfix/login-error` to remote | `git claw bugfix publish login-error` |
| **Start hotfix** | Creates worktree for `hotfix/security-patch` | `git claw hotfix start security-patch` |
| **Publish hotfix** | Pushes `hotfix/security-patch` to remote | `git claw hotfix publish security-patch` |
| **Finish fix** | Runs hooks, merges into `main_branch`, cleans up | `git claw finish security-patch` |

---

## Spikes (Disposable POCs)

Spikes are throwaway branches (`spike/<name>`) meant to be discarded without merging.

| Action | Description | Command |
|---|---|---|
| **Start a spike** | Creates isolated worktree for `spike/vector-db` | `git claw spike start vector-db` |
| **Drop a spike** | Force-removes worktree and branch, frees Slot ID, returns shell to `main` | `git claw spike drop vector-db` |
| **Drop spike (JSON)** | Emits `{ name, branch, slot_id, primary_root }` | `git claw spike drop vector-db --json` |

---

## Docker, Test DBs & Environments

- **Untracked Files (`[files].copy`)**: Copied into every worktree; `.env` files have ports, `COMPOSE_PROJECT_NAME`, `TEST_DATABASE_NAME`, and `CLAW_TEST_DB` updated in-place (`test_<db>_slot_<id>`).
- **Docker Compose (`[docker]`)**: Generates `docker-compose.override.yml` with `container_name: !reset`, shared services disabled (`scale: 0`), external network/volume wiring, and per-slot `TEST_DATABASE_NAME` / `CLAW_TEST_DB`.
- **Environments (`[environment]`)**: Propagates `.python-version` (`PYENV_VERSION`), symlinks `.venv` (`VIRTUAL_ENV` + `PATH` for `uv`/`venv`), and copies `.nvmrc`, `.node-version`, `.envrc`.
- **Herdr Integration**: Auto-opens new worktree branches in Herdr when `HERDR_ENV=1` (disable with `CLAW_DISABLE_HERDR=1`).

---

## Workspace, Inspection & AI Agents

### List active workspaces

```bash
git claw list
git claw list --json
```

`git claw list --json` outputs:

```json
{
  "worktrees": [
    {
      "slot_id": 1,
      "name": "auth-flow",
      "branch": "feature/auth-flow",
      "path": "/home/dev/.git-claw/worktrees/my-app/auth-flow",
      "ports": { "PORT_WEB": 8001 },
      "status": "active"
    }
  ]
}
```

> **Auto-Healing Garbage Collection**: Manually deleted folders are detected and reclaimed automatically on `list` and `start`.

---

## Releases (SemVer & Changelog)

```bash
# Automatic mode (Conventional Commits -> CHANGELOG.md -> manifest sync -> annotated tag):
git claw tag

# Explicit SemVer override:
git claw tag v1.2.0
```

Synchronizes `Cargo.toml` (`Cargo.lock` via `cargo check`) and `pyproject.toml` / `project.toml` (`uv.lock` via `uv lock`).

---

## Commands Quick Reference

| Command | Action |
|---|---|
| `git claw init [-y] [--json]` | Initialize or update `.git-claw.toml` |
| `git claw list [--json]` | Display active worktrees, slots, and ports |
| `git claw feature\|bugfix\|hotfix start <name> [--isolated] [--cd] [--json]` | Create typed isolated worktree |
| `git claw issue list [--mine] [-l\|--label <l>] [--limit <n>] [--remote <r>] [--json]` | List open forge issues (read-only; alias: `issues`) |
| `git claw issue view <number> [--web] [--remote <r>] [--json]` | Inspect forge issue details or open in browser |
| `git claw issue start <number> [-t\|--type feature\|bugfix\|hotfix] [--name <slug>] [--isolated] [--cd] [--force] [--remote <r>] [--json]` | Start an isolated issue-linked worktree with inferred type and slug |
| `git claw spike start <name> [--isolated] [--cd] [--json]` | Create disposable experiment worktree |
| `git claw spike drop <name> [--json]` | Discard spike worktree and branch without merging |
| `git claw publish [<name>] [--remote <r>] [--json]` | Push worktree branch to remote with upstream tracking |
| `git claw pr list [--state open\|closed\|merged\|all] [--limit <n>] [--remote <r>] [--json]` | List repository PRs/MRs across all authors (read-only) |
| `git claw pr checkout <number> [--name <slug>] [--isolated] [--cd] [--remote <r>] [--json]` | Fetch a PR/MR into an isolated review worktree |
| `git claw pr approve [<num\|name>] [-c\|--comment <msg>] [--remote <r>] [--json]` | Approve a PR/MR by number or active/named worktree |
| `git claw pr create [<name>] [-t\|--title <t>] [-b\|--body <b>] [--draft] [--base <br>] [--remote <r>] [--web] [--force] [--json]` | Push branch and create/reuse PR or MR (aliases: `pull-request`, `mr`) |
| `git claw pr status [<name>] [-a\|--all] [--remote <r>] [--json]` | Read-only inspection of PR state, reviews, CI checks, and mergeability |
| `git claw pr sync [<name>] [-a\|--all] [--remote <r>] [-k\|--keep-remote] [--force] [--json]` | Clean up merged PR worktrees, release slots, run `post_finish`, pull `main` |
| `git claw pr merge [<num\|name>] [--squash\|--rebase\|--merge] [--remote <r>] [-k\|--keep-remote] [--force] [--json]` | Merge PR on forge (cleaning up local worktree if present and pulling `main`) |
| `git claw pr open [<num\|name>] [--remote <r>]` | Open PR/MR by worktree name or PR number in web browser |
| `git claw finish [<name>] [--force] [-k\|--keep-remote] [--json]` | Run hooks, merge into `main`, delete branch, and cleanup |
| `git claw open [<name>]` | Open worktree directory in configured editor (accepts name, branch, `#<issue>`, or `#<pr>`) |
| `git claw run [<name>] <cmd...>` | Execute command inside worktree with `.env.worktree` |
| `git claw cd [<name>]` | Output worktree path for shell navigation (accepts name, branch, `#<issue>`, or `#<pr>`) |
| `git claw tag [<version>]` | Commitizen auto bump or explicit release tag |
| `git claw shell-hook [bash\|zsh\|fish]` | Emit shell auto-cd integration script |
| `git claw completion <shell>` | Output shell completion script |
