---
title: 'Forge Issue primitives, slug/type inference, and SlotRecord issue metadata'
type: 'feature'
ticket: 1
created: '2026-12-15'
status: 'done'
route: 'full'
risk: 'low'
review: 'quick'
---

## Intent

**Problem:** `git-claw` cannot query issues from GitHub (`gh`) or GitLab (`glab`), derive safe branch types/names from issue metadata, or record which issue a worktree slot is resolving.

**Approach:**
1. Extend `src/infra/pr.rs` (reusing `ForgeKind`, `PrError`, `GhProvider`, `GlabProvider` — zero new crates):
   - Add `IssueInfo { number: u64, title: String, body: String, state: String, url: String, labels: Vec<String>, assignees: Vec<String> }`.
   - Add `IssueListFilter<'a> { mine: bool, label: Option<&'a str>, limit: u32 }`.
   - Extend `PrProvider` (or add `IssueProvider` implemented by `GhProvider` and `GlabProvider` — extending `PrProvider` or a dedicated `IssueProvider` trait keeps mocks super clean; dedicated `IssueProvider` trait avoids breaking existing `MockPrProvider` in `tests/test_pr_workflow.rs`!).
   - Add pure JSON parsers: `parse_gh_issue_json`, `parse_gh_issue_list_json`, `parse_glab_issue_json`, `parse_glab_issue_list_json` (handling explicit JSON `null` defensively!).
   - Implement `list_issues`, `get_issue`, `open_issue` on `GhProvider` (`gh issue list/view`) and `GlabProvider` (`glab issue list/view`).
2. Add pure helpers (in `src/core/branch.rs` or `src/workflow/issue.rs`):
   - `infer_branch_type_from_labels(labels: &[String]) -> BranchType` (`hotfix`/`critical`/`security`/`urgent` -> `Hotfix`, `bug`/`defect`/`fix` -> `Bugfix`, else `Feature`).
   - `slugify_issue_title(number: u64, title: &str) -> String` -> valid kebab-case leaf name `<number>-<slug>` (lowercase ASCII alphanumeric + `-`, collapsed dashes, capped around 50 chars, guaranteed valid under `validate_leaf_name` even if title is non-ASCII/punctuation-only -> fallback `issue-<number>`).
3. Extend `SlotRecord` in `src/infra/registry.rs`:
   - Add `#[serde(default, skip_serializing_if = "Option::is_none")] pub issue_number: Option<u64>` and `#[serde(default, skip_serializing_if = "Option::is_none")] pub issue_title: Option<String>`.

## Acceptance Criteria
1. `parse_gh_issue_*` and `parse_glab_issue_*` parse single issues and arrays safely including null fields and nested label/assignee objects.
2. `infer_branch_type_from_labels` and `slugify_issue_title` always produce valid `BranchType` and `validate_leaf_name`-compliant slugs.
3. Existing `slots.json` files without `issue_number`/`issue_title` deserialize cleanly.
4. Zero new Cargo dependencies.
