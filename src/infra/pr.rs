//! Pull Request / Merge Request forge provider abstraction (`gh` and `glab`).
//!
//! Delegates forge API operations to authenticated external CLIs (`gh` for GitHub,
//! `glab` for GitLab) without adding heavy HTTP/TLS crate dependencies.

use crate::infra::error::PrError;
use serde::Deserialize;
use std::fmt;
use std::path::Path;
use std::process::{Command, Output};

/// Supported Git hosting forges for PR / MR orchestration.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{detect_forge_kind, ForgeKind};
///
/// let kind = detect_forge_kind("git@github.com:acme/demo.git", None).unwrap();
/// assert_eq!(kind, ForgeKind::GitHub);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForgeKind {
    GitHub,
    GitLab,
}

/// Normalized lifecycle state of a Pull Request or Merge Request.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::PrState;
///
/// assert_eq!(PrState::Open.to_string(), "OPEN");
/// assert_eq!(PrState::Draft.to_string(), "DRAFT");
/// assert_eq!(PrState::Merged.to_string(), "MERGED");
/// assert_eq!(PrState::Closed.to_string(), "CLOSED");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrState {
    Open,
    Draft,
    Merged,
    Closed,
}

impl fmt::Display for PrState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrState::Open => write!(f, "OPEN"),
            PrState::Draft => write!(f, "DRAFT"),
            PrState::Merged => write!(f, "MERGED"),
            PrState::Closed => write!(f, "CLOSED"),
        }
    }
}

/// Normalized review approval decision for a Pull Request or Merge Request.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::ReviewDecision;
///
/// assert_eq!(ReviewDecision::Approved.to_string(), "APPROVED");
/// assert_eq!(ReviewDecision::None.to_string(), "NONE");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewDecision {
    Approved,
    ChangesRequested,
    ReviewRequired,
    None,
}

impl fmt::Display for ReviewDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReviewDecision::Approved => write!(f, "APPROVED"),
            ReviewDecision::ChangesRequested => write!(f, "CHANGES_REQUESTED"),
            ReviewDecision::ReviewRequired => write!(f, "REVIEW_REQUIRED"),
            ReviewDecision::None => write!(f, "NONE"),
        }
    }
}

/// Normalized CI status rollup across checks / pipelines.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::ChecksState;
///
/// assert_eq!(ChecksState::Passing.to_string(), "PASSING");
/// assert_eq!(ChecksState::Failing.to_string(), "FAILING");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChecksState {
    Passing,
    Pending,
    Failing,
    None,
}

impl fmt::Display for ChecksState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChecksState::Passing => write!(f, "PASSING"),
            ChecksState::Pending => write!(f, "PENDING"),
            ChecksState::Failing => write!(f, "FAILING"),
            ChecksState::None => write!(f, "NONE"),
        }
    }
}

/// Normalized mergeability indicator for a Pull Request or Merge Request.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::MergeableState;
///
/// assert_eq!(MergeableState::Mergeable.to_string(), "MERGEABLE");
/// assert_eq!(MergeableState::Conflicting.to_string(), "CONFLICTING");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeableState {
    Mergeable,
    Conflicting,
    Unknown,
}

impl fmt::Display for MergeableState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MergeableState::Mergeable => write!(f, "MERGEABLE"),
            MergeableState::Conflicting => write!(f, "CONFLICTING"),
            MergeableState::Unknown => write!(f, "UNKNOWN"),
        }
    }
}

/// Merge strategy requested when merging a Pull Request or Merge Request on the forge.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::MergeStrategy;
///
/// let strategy = MergeStrategy::Squash;
/// assert_eq!(strategy, MergeStrategy::Squash);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MergeStrategy {
    #[default]
    Merge,
    Squash,
    Rebase,
}

/// Summary metadata returned after creating (or locating an existing) Pull Request.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{PrInfo, PrState};
///
/// let info = PrInfo {
///     number: 42,
///     url: "https://github.com/acme/repo/pull/42".to_string(),
///     branch: "feature/auth".to_string(),
///     base: "main".to_string(),
///     state: PrState::Open,
///     draft: false,
/// };
/// assert_eq!(info.number, 42);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrInfo {
    pub number: u64,
    pub url: String,
    pub branch: String,
    pub base: String,
    pub state: PrState,
    pub draft: bool,
}

/// Full live status snapshot of a Pull Request or Merge Request.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{
///     ChecksState, MergeableState, PrState, PrStatus, ReviewDecision,
/// };
///
/// let status = PrStatus {
///     number: 7,
///     url: "https://github.com/acme/repo/pull/7".to_string(),
///     title: "Add login".to_string(),
///     author: "alice".to_string(),
///     branch: "feature/login".to_string(),
///     base: "main".to_string(),
///     state: PrState::Open,
///     review_decision: ReviewDecision::Approved,
///     checks_state: ChecksState::Passing,
///     mergeable: MergeableState::Mergeable,
///     head_sha: "0123456789abcdef0123456789abcdef01234567".to_string(),
/// };
/// assert_eq!(status.state, PrState::Open);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrStatus {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub author: String,
    pub branch: String,
    pub base: String,
    pub state: PrState,
    pub review_decision: ReviewDecision,
    pub checks_state: ChecksState,
    pub mergeable: MergeableState,
    pub head_sha: String,
}

/// Filtering options for listing repository Pull Requests / Merge Requests via [`PrProvider::list_prs`].
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::PrListFilter;
///
/// let filter = PrListFilter::default();
/// assert_eq!(filter.state, "open");
/// assert_eq!(filter.limit, 30);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrListFilter<'a> {
    pub state: &'a str,
    pub limit: u32,
}

impl Default for PrListFilter<'_> {
    fn default() -> Self {
        Self {
            state: "open",
            limit: 30,
        }
    }
}

/// Parameters for creating a Pull Request or Merge Request via [`PrProvider::create_pr`].
///
/// # Examples
///
/// ```
/// use std::path::Path;
/// use git_claw::infra::pr::CreatePrRequest;
///
/// let req = CreatePrRequest {
///     repo_root: Path::new("."),
///     branch: "feature/auth",
///     base: "main",
///     title: Some("Add OAuth login"),
///     body: None,
///     draft: true,
/// };
/// assert!(req.draft);
/// ```
#[derive(Debug, Clone)]
pub struct CreatePrRequest<'a> {
    pub repo_root: &'a Path,
    pub branch: &'a str,
    pub base: &'a str,
    pub title: Option<&'a str>,
    pub body: Option<&'a str>,
    pub draft: bool,
}

/// Parameters for merging a Pull Request or Merge Request via [`PrProvider::merge_pr`].
///
/// # Examples
///
/// ```
/// use std::path::Path;
/// use git_claw::infra::pr::{MergePrRequest, MergeStrategy};
///
/// let req = MergePrRequest {
///     repo_root: Path::new("."),
///     branch: "feature/auth",
///     strategy: MergeStrategy::Squash,
///     delete_remote: false,
/// };
/// assert_eq!(req.strategy, MergeStrategy::Squash);
/// ```
#[derive(Debug, Clone)]
pub struct MergePrRequest<'a> {
    pub repo_root: &'a Path,
    pub branch: &'a str,
    pub strategy: MergeStrategy,
    pub delete_remote: bool,
}

/// Abstraction over forge CLI backends (`gh`, `glab`, or mock providers in tests).
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{ForgeKind, provider_for_forge};
///
/// let provider = provider_for_forge(ForgeKind::GitHub);
/// let _ = provider;
/// ```
pub trait PrProvider {
    /// Creates a Pull Request or Merge Request for `req.branch` targeting `req.base`.
    fn create_pr(&self, req: &CreatePrRequest<'_>) -> Result<PrInfo, PrError>;

    /// Queries the current status of the PR/MR associated with `branch`, or `Ok(None)` if none exists.
    fn get_pr_status(&self, repo_root: &Path, branch: &str) -> Result<Option<PrStatus>, PrError>;

    /// Merges the PR/MR associated with `req.branch` on the forge.
    fn merge_pr(&self, req: &MergePrRequest<'_>) -> Result<(), PrError>;

    /// Opens the PR/MR associated with `branch` in the user's browser.
    fn open_pr(&self, repo_root: &Path, branch: &str) -> Result<(), PrError>;

    /// Lists Pull Requests / Merge Requests matching `filter` for the repository at `repo_root`.
    fn list_prs(
        &self,
        repo_root: &Path,
        filter: &PrListFilter<'_>,
    ) -> Result<Vec<PrStatus>, PrError>;

    /// Fetches live status metadata for Pull Request / Merge Request `number`.
    fn get_pr_by_number(&self, repo_root: &Path, number: u64) -> Result<PrStatus, PrError>;

    /// Approves Pull Request / Merge Request `number`, optionally attaching a review `comment`.
    fn approve_pr(
        &self,
        repo_root: &Path,
        number: u64,
        comment: Option<&str>,
    ) -> Result<(), PrError>;

    /// Opens Pull Request / Merge Request `number` in the user's web browser.
    fn open_pr_by_number(&self, repo_root: &Path, number: u64) -> Result<(), PrError>;

    /// Merges Pull Request / Merge Request `number` on the forge using `strategy`.
    fn merge_pr_by_number(
        &self,
        repo_root: &Path,
        number: u64,
        strategy: MergeStrategy,
        delete_remote: bool,
    ) -> Result<PrInfo, PrError>;
}

/// Detects the forge kind from a Git remote URL or an explicit configuration override.
///
/// Explicit overrides (`"github"` / `"gitlab"`, case-insensitive) always take precedence
/// over remote URL inspection.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{detect_forge_kind, ForgeKind};
///
/// assert_eq!(
///     detect_forge_kind("https://github.com/acme/repo.git", None).unwrap(),
///     ForgeKind::GitHub
/// );
/// assert_eq!(
///     detect_forge_kind("https://git.internal.corp/acme/repo.git", Some("gitlab")).unwrap(),
///     ForgeKind::GitLab
/// );
/// ```
pub fn detect_forge_kind(
    remote_url: &str,
    override_provider: Option<&str>,
) -> Result<ForgeKind, PrError> {
    if let Some(raw_override) = override_provider {
        let normalized = raw_override.trim().to_ascii_lowercase();
        return match normalized.as_str() {
            "github" => Ok(ForgeKind::GitHub),
            "gitlab" => Ok(ForgeKind::GitLab),
            _ => Err(PrError::UnsupportedProvider(raw_override.to_string())),
        };
    }

    let lower = remote_url.to_ascii_lowercase();
    if lower.contains("github.com") {
        Ok(ForgeKind::GitHub)
    } else if lower.contains("gitlab") {
        Ok(ForgeKind::GitLab)
    } else {
        Err(PrError::ForgeDetectionFailed(remote_url.to_string()))
    }
}

/// Constructs a boxed [`PrProvider`] implementation for the specified [`ForgeKind`].
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{ForgeKind, provider_for_forge};
///
/// let gh = provider_for_forge(ForgeKind::GitHub);
/// let glab = provider_for_forge(ForgeKind::GitLab);
/// let _ = (gh, glab);
/// ```
pub fn provider_for_forge(kind: ForgeKind) -> Box<dyn PrProvider> {
    match kind {
        ForgeKind::GitHub => Box::new(GhProvider),
        ForgeKind::GitLab => Box::new(GlabProvider),
    }
}

#[derive(Debug, Deserialize)]
struct GhAuthor {
    #[serde(default)]
    login: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhPrViewJson {
    number: u64,
    url: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    author: Option<GhAuthor>,
    #[serde(default)]
    head_ref_name: Option<String>,
    #[serde(default)]
    base_ref_name: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    is_draft: Option<bool>,
    #[serde(default)]
    review_decision: Option<String>,
    #[serde(default)]
    mergeable: Option<String>,
    #[serde(default)]
    head_ref_oid: Option<String>,
    #[serde(default)]
    status_check_rollup: Option<Vec<GhCheckItem>>,
}

#[derive(Debug, Deserialize)]
struct GhCheckItem {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    conclusion: Option<String>,
    #[serde(default)]
    state: Option<String>,
}

fn aggregate_gh_checks(items: Option<&[GhCheckItem]>) -> ChecksState {
    let Some(list) = items else {
        return ChecksState::None;
    };
    if list.is_empty() {
        return ChecksState::None;
    }

    let mut has_pending = false;
    let mut has_passing = false;

    for item in list {
        let token = item
            .conclusion
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| item.state.as_deref().filter(|s| !s.is_empty()))
            .or_else(|| item.status.as_deref().filter(|s| !s.is_empty()))
            .unwrap_or("")
            .to_ascii_uppercase();

        match token.as_str() {
            "FAILURE" | "ERROR" | "TIMED_OUT" | "ACTION_REQUIRED" | "CANCELLED"
            | "STARTUP_FAILURE" | "STALE" => return ChecksState::Failing,
            "PENDING" | "IN_PROGRESS" | "QUEUED" | "EXPECTED" | "WAITING" | "REQUESTED" => {
                has_pending = true;
            }
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => {
                has_passing = true;
            }
            _ => {}
        }
    }

    if has_pending {
        ChecksState::Pending
    } else if has_passing {
        ChecksState::Passing
    } else {
        ChecksState::None
    }
}

fn pr_state_priority(state: PrState) -> u8 {
    match state {
        PrState::Open | PrState::Draft => 3,
        PrState::Merged => 2,
        PrState::Closed => 1,
    }
}

fn select_best_pr_status(statuses: Vec<PrStatus>) -> Option<PrStatus> {
    statuses
        .into_iter()
        .max_by_key(|s| (pr_state_priority(s.state), s.number))
}

fn gh_view_to_status(parsed: GhPrViewJson) -> Result<PrStatus, PrError> {
    let is_draft = parsed.is_draft.unwrap_or(false);
    let state_str = parsed.state.as_deref().unwrap_or("");
    let state = match state_str.to_ascii_uppercase().as_str() {
        "OPEN" if is_draft => PrState::Draft,
        "OPEN" => PrState::Open,
        "MERGED" => PrState::Merged,
        "CLOSED" => PrState::Closed,
        other => {
            return Err(PrError::ParseError {
                message: format!("Unknown GitHub PR state '{}'", other),
            });
        }
    };

    let review_decision = match parsed
        .review_decision
        .as_deref()
        .unwrap_or("")
        .to_ascii_uppercase()
        .as_str()
    {
        "APPROVED" => ReviewDecision::Approved,
        "CHANGES_REQUESTED" => ReviewDecision::ChangesRequested,
        "REVIEW_REQUIRED" => ReviewDecision::ReviewRequired,
        _ => ReviewDecision::None,
    };

    let mergeable = match parsed
        .mergeable
        .as_deref()
        .unwrap_or("")
        .to_ascii_uppercase()
        .as_str()
    {
        "MERGEABLE" => MergeableState::Mergeable,
        "CONFLICTING" => MergeableState::Conflicting,
        _ => MergeableState::Unknown,
    };

    let checks_state = aggregate_gh_checks(parsed.status_check_rollup.as_deref());

    Ok(PrStatus {
        number: parsed.number,
        url: parsed.url,
        title: parsed.title.unwrap_or_default(),
        author: parsed.author.and_then(|a| a.login).unwrap_or_default(),
        branch: parsed.head_ref_name.unwrap_or_default(),
        base: parsed.base_ref_name.unwrap_or_default(),
        state,
        review_decision,
        checks_state,
        mergeable,
        head_sha: parsed.head_ref_oid.unwrap_or_default(),
    })
}

/// Parses JSON output from `gh pr view <branch> --json ...` into a normalized [`PrStatus`].
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{parse_gh_pr_view_json, PrState};
///
/// let json = r#"{
///     "number": 12,
///     "url": "https://github.com/acme/repo/pull/12",
///     "headRefName": "feature/x",
///     "baseRefName": "main",
///     "state": "OPEN",
///     "isDraft": true,
///     "reviewDecision": "REVIEW_REQUIRED",
///     "mergeable": "MERGEABLE",
///     "headRefOid": "abc123",
///     "statusCheckRollup": []
/// }"#;
/// let status = parse_gh_pr_view_json(json).unwrap();
/// assert_eq!(status.state, PrState::Draft);
/// assert_eq!(status.number, 12);
/// ```
pub fn parse_gh_pr_view_json(raw: &str) -> Result<PrStatus, PrError> {
    let parsed: GhPrViewJson = serde_json::from_str(raw).map_err(|e| PrError::ParseError {
        message: e.to_string(),
    })?;
    gh_view_to_status(parsed)
}

/// Parses JSON array output from `gh pr list --json ...` into all normalized [`PrStatus`] records.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::parse_gh_pr_list_all_json;
///
/// let json = r#"[
///     {"number": 21, "url": "https://github.com/a/b/pull/21", "title": "Fix", "author": {"login": "alice"}, "headRefName": "fix/x", "baseRefName": "main", "state": "OPEN"}
/// ]"#;
/// let statuses = parse_gh_pr_list_all_json(json).unwrap();
/// assert_eq!(statuses.len(), 1);
/// assert_eq!(statuses[0].author, "alice");
/// ```
pub fn parse_gh_pr_list_all_json(raw: &str) -> Result<Vec<PrStatus>, PrError> {
    let items: Vec<GhPrViewJson> = serde_json::from_str(raw).map_err(|e| PrError::ParseError {
        message: e.to_string(),
    })?;
    let mut statuses = Vec::with_capacity(items.len());
    for item in items {
        statuses.push(gh_view_to_status(item)?);
    }
    Ok(statuses)
}

/// Parses JSON array output from `gh pr list --head <branch> --state all --json ...`,
/// selecting the most relevant PR (`Open`/`Draft` > `Merged` > `Closed`, then highest number).
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{parse_gh_pr_list_json, PrState};
///
/// let json = r#"[
///     {"number": 2, "url": "https://github.com/a/b/pull/2", "headRefName": "feature/x", "baseRefName": "main", "state": "CLOSED"},
///     {"number": 4, "url": "https://github.com/a/b/pull/4", "headRefName": "feature/x", "baseRefName": "main", "state": "MERGED"}
/// ]"#;
/// let status = parse_gh_pr_list_json(json).unwrap().unwrap();
/// assert_eq!(status.number, 4);
/// assert_eq!(status.state, PrState::Merged);
/// ```
pub fn parse_gh_pr_list_json(raw: &str) -> Result<Option<PrStatus>, PrError> {
    Ok(select_best_pr_status(parse_gh_pr_list_all_json(raw)?))
}

#[derive(Debug, Deserialize)]
struct GlabPipelineJson {
    #[serde(default)]
    status: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GlabDiffRefs {
    #[serde(default)]
    head_sha: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GlabAuthor {
    #[serde(default)]
    username: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GlabMrViewJson {
    iid: u64,
    web_url: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    author: Option<GlabAuthor>,
    #[serde(default)]
    source_branch: Option<String>,
    #[serde(default)]
    target_branch: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    draft: Option<bool>,
    #[serde(default)]
    work_in_progress: Option<bool>,
    #[serde(default)]
    has_conflicts: Option<bool>,
    #[serde(default)]
    sha: Option<String>,
    #[serde(default)]
    diff_refs: Option<GlabDiffRefs>,
    #[serde(default)]
    approved: Option<bool>,
    #[serde(default)]
    head_pipeline: Option<GlabPipelineJson>,
}

fn glab_view_to_status(parsed: GlabMrViewJson) -> Result<PrStatus, PrError> {
    let is_draft = parsed.draft.unwrap_or(false) || parsed.work_in_progress.unwrap_or(false);
    let state_str = parsed.state.as_deref().unwrap_or("");
    let state = match state_str.to_ascii_lowercase().as_str() {
        "opened" | "open" if is_draft => PrState::Draft,
        "opened" | "open" => PrState::Open,
        "merged" => PrState::Merged,
        "closed" => PrState::Closed,
        other => {
            return Err(PrError::ParseError {
                message: format!("Unknown GitLab MR state '{}'", other),
            });
        }
    };

    let review_decision = match parsed.approved {
        Some(true) => ReviewDecision::Approved,
        Some(false) => ReviewDecision::ReviewRequired,
        None => ReviewDecision::None,
    };

    let checks_state = match parsed
        .head_pipeline
        .as_ref()
        .and_then(|p| p.status.as_deref())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("success" | "passed") => ChecksState::Passing,
        Some("failed" | "canceled" | "cancelled") => ChecksState::Failing,
        Some(
            "running" | "pending" | "created" | "waiting_for_resource" | "preparing" | "scheduled",
        ) => ChecksState::Pending,
        _ => ChecksState::None,
    };

    let mergeable = match parsed.has_conflicts {
        Some(true) => MergeableState::Conflicting,
        Some(false) => MergeableState::Mergeable,
        None => MergeableState::Unknown,
    };

    let head_sha = parsed
        .sha
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            parsed
                .diff_refs
                .and_then(|d| d.head_sha)
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_default();

    Ok(PrStatus {
        number: parsed.iid,
        url: parsed.web_url,
        title: parsed.title.unwrap_or_default(),
        author: parsed.author.and_then(|a| a.username).unwrap_or_default(),
        branch: parsed.source_branch.unwrap_or_default(),
        base: parsed.target_branch.unwrap_or_default(),
        state,
        review_decision,
        checks_state,
        mergeable,
        head_sha,
    })
}

/// Parses JSON output from `glab mr view <branch> --output json` into a normalized [`PrStatus`].
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{parse_glab_mr_view_json, PrState};
///
/// let json = r#"{
///     "iid": 9,
///     "web_url": "https://gitlab.com/acme/repo/-/merge_requests/9",
///     "source_branch": "feature/y",
///     "target_branch": "main",
///     "state": "merged",
///     "draft": false,
///     "has_conflicts": false,
///     "sha": "def456"
/// }"#;
/// let status = parse_glab_mr_view_json(json).unwrap();
/// assert_eq!(status.state, PrState::Merged);
/// assert_eq!(status.number, 9);
/// ```
pub fn parse_glab_mr_view_json(raw: &str) -> Result<PrStatus, PrError> {
    let parsed: GlabMrViewJson = serde_json::from_str(raw).map_err(|e| PrError::ParseError {
        message: e.to_string(),
    })?;
    glab_view_to_status(parsed)
}

/// Parses JSON array output from `glab mr list --output json` into all normalized [`PrStatus`] records.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::parse_glab_mr_list_all_json;
///
/// let json = r#"[
///     {"iid": 3, "web_url": "https://gitlab.com/a/b/-/merge_requests/3", "title": "Fix", "author": {"username": "bob"}, "source_branch": "feature/y", "target_branch": "main", "state": "opened"}
/// ]"#;
/// let statuses = parse_glab_mr_list_all_json(json).unwrap();
/// assert_eq!(statuses.len(), 1);
/// assert_eq!(statuses[0].author, "bob");
/// ```
pub fn parse_glab_mr_list_all_json(raw: &str) -> Result<Vec<PrStatus>, PrError> {
    let items: Vec<GlabMrViewJson> =
        serde_json::from_str(raw).map_err(|e| PrError::ParseError {
            message: e.to_string(),
        })?;
    let mut statuses = Vec::with_capacity(items.len());
    for item in items {
        statuses.push(glab_view_to_status(item)?);
    }
    Ok(statuses)
}

/// Parses JSON array output from `glab mr list --source-branch <branch> --all --output json`,
/// selecting the most relevant MR (`Open`/`Draft` > `Merged` > `Closed`, then highest `iid`).
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{parse_glab_mr_list_json, PrState};
///
/// let json = r#"[
///     {"iid": 3, "web_url": "https://gitlab.com/a/b/-/merge_requests/3", "source_branch": "feature/y", "target_branch": "main", "state": "merged"}
/// ]"#;
/// let status = parse_glab_mr_list_json(json).unwrap().unwrap();
/// assert_eq!(status.number, 3);
/// assert_eq!(status.state, PrState::Merged);
/// ```
pub fn parse_glab_mr_list_json(raw: &str) -> Result<Option<PrStatus>, PrError> {
    Ok(select_best_pr_status(parse_glab_mr_list_all_json(raw)?))
}

fn run_cli(
    cli: &str,
    install_hint: &str,
    repo_root: &Path,
    args: &[&str],
) -> Result<Output, PrError> {
    Command::new(cli)
        .current_dir(repo_root)
        .args(args)
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                PrError::CliNotFound {
                    cli: cli.to_string(),
                    install_hint: install_hint.to_string(),
                }
            } else {
                PrError::ProcessFailed(e)
            }
        })
}

fn is_auth_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("not logged into")
        || lower.contains("gh auth login")
        || lower.contains("glab auth login")
        || lower.contains("authentication required")
        || lower.contains("failed to authenticate")
        || lower.contains("401 unauthorized")
        || lower.contains("no token")
}

fn classify_cli_error(cli: &str, args: &[&str], stderr: &str) -> PrError {
    let trimmed = stderr.trim().to_string();
    if is_auth_error(&trimmed) {
        PrError::AuthRequired {
            cli: cli.to_string(),
            message: trimmed,
        }
    } else {
        PrError::CommandFailed {
            command: format!("{} {}", cli, args.join(" ")),
            message: trimmed,
        }
    }
}

fn parse_url_and_number_from_stdout(stdout: &str) -> Option<(String, u64)> {
    for token in stdout.split_whitespace().rev() {
        if token.starts_with("http://") || token.starts_with("https://") {
            let clean = token.trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && c != '/');
            let number = clean
                .rsplit('/')
                .next()
                .and_then(|segment| segment.parse::<u64>().ok())
                .unwrap_or(0);
            return Some((clean.to_string(), number));
        }
    }
    None
}

/// GitHub Pull Request provider backed by the official `gh` CLI.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::GhProvider;
///
/// let provider = GhProvider;
/// let _ = provider;
/// ```
#[derive(Debug, Default, Clone, Copy)]
pub struct GhProvider;

const GH_INSTALL_HINT: &str =
    "Install GitHub CLI from https://cli.github.com and run `gh auth login`.";
const GH_VIEW_FIELDS: &str = "number,url,title,headRefName,baseRefName,state,isDraft,reviewDecision,mergeable,statusCheckRollup,headRefOid,author";

fn gh_merge_target(repo_root: &Path, target: &str, strategy: MergeStrategy) -> Result<(), PrError> {
    let strategy_flag = match strategy {
        MergeStrategy::Merge => "--merge",
        MergeStrategy::Squash => "--squash",
        MergeStrategy::Rebase => "--rebase",
    };
    let args = ["pr", "merge", target, strategy_flag];
    let output = run_cli("gh", GH_INSTALL_HINT, repo_root, &args)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(classify_cli_error("gh", &args, &stderr));
    }
    Ok(())
}

impl PrProvider for GhProvider {
    fn create_pr(&self, req: &CreatePrRequest<'_>) -> Result<PrInfo, PrError> {
        let mut args: Vec<&str> = vec!["pr", "create", "--head", req.branch, "--base", req.base];
        if let Some(title) = req.title {
            args.push("--title");
            args.push(title);
        }
        if let Some(body) = req.body {
            args.push("--body");
            args.push(body);
        }
        if req.title.is_none() || req.body.is_none() {
            args.push("--fill");
        }
        if req.draft {
            args.push("--draft");
        }

        let output = run_cli("gh", GH_INSTALL_HINT, req.repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("gh", &args, &stderr));
        }

        if let Ok(Some(status)) = self.get_pr_status(req.repo_root, req.branch) {
            return Ok(PrInfo {
                number: status.number,
                url: status.url,
                branch: if status.branch.is_empty() {
                    req.branch.to_string()
                } else {
                    status.branch
                },
                base: if status.base.is_empty() {
                    req.base.to_string()
                } else {
                    status.base
                },
                state: status.state,
                draft: status.state == PrState::Draft,
            });
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let (url, number) = parse_url_and_number_from_stdout(&stdout)
            .unwrap_or_else(|| (stdout.trim().to_string(), 0));
        Ok(PrInfo {
            number,
            url,
            branch: req.branch.to_string(),
            base: req.base.to_string(),
            state: if req.draft {
                PrState::Draft
            } else {
                PrState::Open
            },
            draft: req.draft,
        })
    }

    fn get_pr_status(&self, repo_root: &Path, branch: &str) -> Result<Option<PrStatus>, PrError> {
        let args = ["pr", "view", branch, "--json", GH_VIEW_FIELDS];
        let output = run_cli("gh", GH_INSTALL_HINT, repo_root, &args)?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let lower = stderr.to_ascii_lowercase();
            if lower.contains("no pull requests found")
                || lower.contains("could not resolve to a pullrequest")
                || lower.contains("no open pull requests")
            {
                let list_args = [
                    "pr",
                    "list",
                    "--head",
                    branch,
                    "--state",
                    "all",
                    "--limit",
                    "5",
                    "--json",
                    GH_VIEW_FIELDS,
                ];
                let list_out = run_cli("gh", GH_INSTALL_HINT, repo_root, &list_args)?;
                if !list_out.status.success() {
                    let list_stderr = String::from_utf8_lossy(&list_out.stderr);
                    return Err(classify_cli_error("gh", &list_args, &list_stderr));
                }
                let list_stdout = String::from_utf8_lossy(&list_out.stdout);
                return parse_gh_pr_list_json(&list_stdout);
            }
            return Err(classify_cli_error("gh", &args, &stderr));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_gh_pr_view_json(&stdout).map(Some)
    }

    fn merge_pr(&self, req: &MergePrRequest<'_>) -> Result<(), PrError> {
        gh_merge_target(req.repo_root, req.branch, req.strategy)
    }

    fn open_pr(&self, repo_root: &Path, branch: &str) -> Result<(), PrError> {
        let args = ["pr", "view", branch, "--web"];
        let output = run_cli("gh", GH_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("gh", &args, &stderr));
        }
        Ok(())
    }

    fn list_prs(
        &self,
        repo_root: &Path,
        filter: &PrListFilter<'_>,
    ) -> Result<Vec<PrStatus>, PrError> {
        let limit = if filter.limit == 0 { 30 } else { filter.limit };
        let limit_str = limit.to_string();
        let state = if filter.state.is_empty() {
            "open"
        } else {
            filter.state
        };
        let args = [
            "pr",
            "list",
            "--state",
            state,
            "--limit",
            &limit_str,
            "--json",
            GH_VIEW_FIELDS,
        ];
        let output = run_cli("gh", GH_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("gh", &args, &stderr));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_gh_pr_list_all_json(&stdout)
    }

    fn get_pr_by_number(&self, repo_root: &Path, number: u64) -> Result<PrStatus, PrError> {
        let num_str = number.to_string();
        let args = ["pr", "view", &num_str, "--json", GH_VIEW_FIELDS];
        let output = run_cli("gh", GH_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("gh", &args, &stderr));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_gh_pr_view_json(&stdout)
    }

    fn approve_pr(
        &self,
        repo_root: &Path,
        number: u64,
        comment: Option<&str>,
    ) -> Result<(), PrError> {
        let num_str = number.to_string();
        let mut args: Vec<&str> = vec!["pr", "review", &num_str, "--approve"];
        if let Some(body) = comment {
            args.push("--body");
            args.push(body);
        }
        let output = run_cli("gh", GH_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("gh", &args, &stderr));
        }
        Ok(())
    }

    fn open_pr_by_number(&self, repo_root: &Path, number: u64) -> Result<(), PrError> {
        let num_str = number.to_string();
        let args = ["pr", "view", &num_str, "--web"];
        let output = run_cli("gh", GH_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("gh", &args, &stderr));
        }
        Ok(())
    }

    fn merge_pr_by_number(
        &self,
        repo_root: &Path,
        number: u64,
        strategy: MergeStrategy,
        _delete_remote: bool,
    ) -> Result<PrInfo, PrError> {
        let status = self.get_pr_by_number(repo_root, number)?;
        let num_str = number.to_string();
        gh_merge_target(repo_root, &num_str, strategy)?;
        Ok(PrInfo {
            number: status.number,
            url: status.url,
            branch: status.branch,
            base: status.base,
            state: PrState::Merged,
            draft: false,
        })
    }
}

/// GitLab Merge Request provider backed by the official `glab` CLI.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::GlabProvider;
///
/// let provider = GlabProvider;
/// let _ = provider;
/// ```
#[derive(Debug, Default, Clone, Copy)]
pub struct GlabProvider;

const GLAB_INSTALL_HINT: &str =
    "Install GitLab CLI from https://gitlab.com/gitlab-org/cli and run `glab auth login`.";

fn glab_merge_target(
    repo_root: &Path,
    target: &str,
    strategy: MergeStrategy,
    delete_remote: bool,
) -> Result<(), PrError> {
    let mut args = vec!["mr", "merge", target, "--yes"];
    match strategy {
        MergeStrategy::Merge => {}
        MergeStrategy::Squash => args.push("--squash"),
        MergeStrategy::Rebase => args.push("--rebase"),
    }
    if !delete_remote {
        args.push("--remove-source-branch=false");
    }
    let output = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &args)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(classify_cli_error("glab", &args, &stderr));
    }
    Ok(())
}

impl PrProvider for GlabProvider {
    fn create_pr(&self, req: &CreatePrRequest<'_>) -> Result<PrInfo, PrError> {
        let mut args: Vec<&str> = vec![
            "mr",
            "create",
            "--source-branch",
            req.branch,
            "--target-branch",
            req.base,
            "--yes",
        ];
        if let Some(title) = req.title {
            args.push("--title");
            args.push(title);
        }
        if let Some(body) = req.body {
            args.push("--description");
            args.push(body);
        }
        if req.title.is_none() || req.body.is_none() {
            args.push("--fill");
        }
        if req.draft {
            args.push("--draft");
        }

        let output = run_cli("glab", GLAB_INSTALL_HINT, req.repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("glab", &args, &stderr));
        }

        if let Ok(Some(status)) = self.get_pr_status(req.repo_root, req.branch) {
            return Ok(PrInfo {
                number: status.number,
                url: status.url,
                branch: if status.branch.is_empty() {
                    req.branch.to_string()
                } else {
                    status.branch
                },
                base: if status.base.is_empty() {
                    req.base.to_string()
                } else {
                    status.base
                },
                state: status.state,
                draft: status.state == PrState::Draft,
            });
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let (url, number) = parse_url_and_number_from_stdout(&stdout)
            .unwrap_or_else(|| (stdout.trim().to_string(), 0));
        Ok(PrInfo {
            number,
            url,
            branch: req.branch.to_string(),
            base: req.base.to_string(),
            state: if req.draft {
                PrState::Draft
            } else {
                PrState::Open
            },
            draft: req.draft,
        })
    }

    fn get_pr_status(&self, repo_root: &Path, branch: &str) -> Result<Option<PrStatus>, PrError> {
        let args = ["mr", "view", branch, "--output", "json"];
        let output = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &args)?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let lower = stderr.to_ascii_lowercase();
            if lower.contains("no open merge request")
                || lower.contains("no merge requests")
                || lower.contains("no merge request")
            {
                let list_args = [
                    "mr",
                    "list",
                    "--source-branch",
                    branch,
                    "--all",
                    "--output",
                    "json",
                ];
                let list_out = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &list_args)?;
                if !list_out.status.success() {
                    let list_stderr = String::from_utf8_lossy(&list_out.stderr);
                    return Err(classify_cli_error("glab", &list_args, &list_stderr));
                }
                let list_stdout = String::from_utf8_lossy(&list_out.stdout);
                return parse_glab_mr_list_json(&list_stdout);
            }
            return Err(classify_cli_error("glab", &args, &stderr));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_glab_mr_view_json(&stdout).map(Some)
    }

    fn merge_pr(&self, req: &MergePrRequest<'_>) -> Result<(), PrError> {
        glab_merge_target(req.repo_root, req.branch, req.strategy, req.delete_remote)
    }

    fn open_pr(&self, repo_root: &Path, branch: &str) -> Result<(), PrError> {
        let args = ["mr", "view", branch, "--web"];
        let output = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("glab", &args, &stderr));
        }
        Ok(())
    }

    fn list_prs(
        &self,
        repo_root: &Path,
        filter: &PrListFilter<'_>,
    ) -> Result<Vec<PrStatus>, PrError> {
        let limit = if filter.limit == 0 { 30 } else { filter.limit };
        let limit_str = limit.to_string();
        let mut args: Vec<&str> = vec!["mr", "list", "--per-page", &limit_str, "--output", "json"];
        match filter.state.to_ascii_lowercase().as_str() {
            "merged" => args.push("--merged"),
            "closed" => args.push("--closed"),
            "all" => args.push("--all"),
            _ => {}
        }
        let output = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("glab", &args, &stderr));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_glab_mr_list_all_json(&stdout)
    }

    fn get_pr_by_number(&self, repo_root: &Path, number: u64) -> Result<PrStatus, PrError> {
        let num_str = number.to_string();
        let args = ["mr", "view", &num_str, "--output", "json"];
        let output = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("glab", &args, &stderr));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_glab_mr_view_json(&stdout)
    }

    fn approve_pr(
        &self,
        repo_root: &Path,
        number: u64,
        comment: Option<&str>,
    ) -> Result<(), PrError> {
        let num_str = number.to_string();
        let args = ["mr", "approve", &num_str];
        let output = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("glab", &args, &stderr));
        }
        if let Some(msg) = comment {
            let note_args = ["mr", "note", &num_str, "--message", msg];
            let note_out = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &note_args)?;
            if !note_out.status.success() {
                let stderr = String::from_utf8_lossy(&note_out.stderr);
                return Err(classify_cli_error("glab", &note_args, &stderr));
            }
        }
        Ok(())
    }

    fn open_pr_by_number(&self, repo_root: &Path, number: u64) -> Result<(), PrError> {
        let num_str = number.to_string();
        let args = ["mr", "view", &num_str, "--web"];
        let output = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("glab", &args, &stderr));
        }
        Ok(())
    }

    fn merge_pr_by_number(
        &self,
        repo_root: &Path,
        number: u64,
        strategy: MergeStrategy,
        delete_remote: bool,
    ) -> Result<PrInfo, PrError> {
        let status = self.get_pr_by_number(repo_root, number)?;
        let num_str = number.to_string();
        glab_merge_target(repo_root, &num_str, strategy, delete_remote)?;
        Ok(PrInfo {
            number: status.number,
            url: status.url,
            branch: status.branch,
            base: status.base,
            state: PrState::Merged,
            draft: false,
        })
    }
}

/// Normalized forge issue metadata returned by [`IssueProvider`].
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::IssueInfo;
///
/// let issue = IssueInfo {
///     number: 42,
///     title: "Fix login crash".to_string(),
///     body: "Stack trace attached".to_string(),
///     state: "OPEN".to_string(),
///     url: "https://github.com/acme/repo/issues/42".to_string(),
///     labels: vec!["bug".to_string()],
///     assignees: vec!["alice".to_string()],
/// };
/// assert_eq!(issue.number, 42);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueInfo {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub state: String,
    pub url: String,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
}

/// Filtering options for listing open forge issues via [`IssueProvider::list_issues`].
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::IssueListFilter;
///
/// let filter = IssueListFilter {
///     mine: true,
///     label: Some("bug"),
///     limit: 20,
/// };
/// assert!(filter.mine);
/// assert_eq!(filter.limit, 20);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueListFilter<'a> {
    pub mine: bool,
    pub label: Option<&'a str>,
    pub limit: u32,
}

impl Default for IssueListFilter<'_> {
    fn default() -> Self {
        Self {
            mine: false,
            label: None,
            limit: 30,
        }
    }
}

/// Abstraction over forge issue backends (`gh`, `glab`, or mock providers in tests).
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{issue_provider_for_forge, ForgeKind};
///
/// let provider = issue_provider_for_forge(ForgeKind::GitHub);
/// let _ = provider;
/// ```
pub trait IssueProvider {
    /// Lists open issues matching `filter` for the repository at `repo_root`.
    fn list_issues(
        &self,
        repo_root: &Path,
        filter: &IssueListFilter<'_>,
    ) -> Result<Vec<IssueInfo>, PrError>;

    /// Fetches full details for issue `number`.
    fn get_issue(&self, repo_root: &Path, number: u64) -> Result<IssueInfo, PrError>;

    /// Opens issue `number` in the user's web browser.
    fn open_issue(&self, repo_root: &Path, number: u64) -> Result<(), PrError>;
}

/// Constructs a boxed [`IssueProvider`] implementation for the specified [`ForgeKind`].
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::{issue_provider_for_forge, ForgeKind};
///
/// let gh = issue_provider_for_forge(ForgeKind::GitHub);
/// let glab = issue_provider_for_forge(ForgeKind::GitLab);
/// let _ = (gh, glab);
/// ```
pub fn issue_provider_for_forge(forge: ForgeKind) -> Box<dyn IssueProvider> {
    match forge {
        ForgeKind::GitHub => Box::new(GhProvider),
        ForgeKind::GitLab => Box::new(GlabProvider),
    }
}

fn normalize_issue_state(raw: Option<&str>) -> String {
    let trimmed = raw.unwrap_or("").trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "opened" | "open" => "OPEN".to_string(),
        "closed" => "CLOSED".to_string(),
        "" => String::new(),
        _ => trimmed.to_ascii_uppercase(),
    }
}

#[derive(Debug, Deserialize)]
struct GhLabelJson {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhAssigneeJson {
    #[serde(default)]
    login: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhIssueJson {
    number: u64,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    labels: Option<Vec<GhLabelJson>>,
    #[serde(default)]
    assignees: Option<Vec<GhAssigneeJson>>,
}

fn gh_issue_to_info(parsed: GhIssueJson) -> IssueInfo {
    let labels = parsed
        .labels
        .unwrap_or_default()
        .into_iter()
        .filter_map(|l| l.name.filter(|s| !s.is_empty()))
        .collect();
    let assignees = parsed
        .assignees
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| a.login.filter(|s| !s.is_empty()))
        .collect();

    IssueInfo {
        number: parsed.number,
        title: parsed.title.unwrap_or_default(),
        body: parsed.body.unwrap_or_default(),
        state: normalize_issue_state(parsed.state.as_deref()),
        url: parsed.url.unwrap_or_default(),
        labels,
        assignees,
    }
}

/// Parses JSON output from `gh issue view <num> --json ...` into a normalized [`IssueInfo`].
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::parse_gh_issue_json;
///
/// let raw = r#"{"number": 42, "title": "Fix bug", "body": null, "state": "OPEN", "url": "https://github.com/acme/repo/issues/42", "labels": [{"name": "bug"}], "assignees": [{"login": "alice"}]}"#;
/// let issue = parse_gh_issue_json(raw).unwrap();
/// assert_eq!(issue.number, 42);
/// assert_eq!(issue.labels, vec!["bug"]);
/// ```
pub fn parse_gh_issue_json(raw: &str) -> Result<IssueInfo, PrError> {
    let parsed: GhIssueJson = serde_json::from_str(raw).map_err(|e| PrError::ParseError {
        message: e.to_string(),
    })?;
    Ok(gh_issue_to_info(parsed))
}

/// Parses JSON array output from `gh issue list --json ...` into normalized [`IssueInfo`] records.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::parse_gh_issue_list_json;
///
/// let raw = r#"[{"number": 1, "title": "Demo", "body": "", "state": "OPEN", "url": "https://github.com/acme/repo/issues/1", "labels": [], "assignees": []}]"#;
/// let issues = parse_gh_issue_list_json(raw).unwrap();
/// assert_eq!(issues.len(), 1);
/// assert_eq!(issues[0].number, 1);
/// ```
pub fn parse_gh_issue_list_json(raw: &str) -> Result<Vec<IssueInfo>, PrError> {
    let items: Vec<GhIssueJson> = serde_json::from_str(raw).map_err(|e| PrError::ParseError {
        message: e.to_string(),
    })?;
    Ok(items.into_iter().map(gh_issue_to_info).collect())
}

#[derive(Debug, Deserialize)]
struct GlabAssigneeJson {
    #[serde(default)]
    username: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GlabIssueJson {
    iid: u64,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    web_url: Option<String>,
    #[serde(default)]
    labels: Option<Vec<String>>,
    #[serde(default)]
    assignees: Option<Vec<GlabAssigneeJson>>,
    #[serde(default)]
    assignee: Option<GlabAssigneeJson>,
}

fn glab_issue_to_info(parsed: GlabIssueJson) -> IssueInfo {
    let labels = parsed
        .labels
        .unwrap_or_default()
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();

    let mut assignees: Vec<String> = parsed
        .assignees
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| a.username.filter(|s| !s.is_empty()))
        .collect();
    if assignees.is_empty() {
        if let Some(username) = parsed
            .assignee
            .and_then(|a| a.username)
            .filter(|s| !s.is_empty())
        {
            assignees.push(username);
        }
    }

    IssueInfo {
        number: parsed.iid,
        title: parsed.title.unwrap_or_default(),
        body: parsed.description.unwrap_or_default(),
        state: normalize_issue_state(parsed.state.as_deref()),
        url: parsed.web_url.unwrap_or_default(),
        labels,
        assignees,
    }
}

/// Parses JSON output from `glab issue view <num> --output json` into a normalized [`IssueInfo`].
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::parse_glab_issue_json;
///
/// let raw = r#"{"iid": 9, "title": "Fix CI", "description": null, "state": "opened", "web_url": "https://gitlab.com/acme/repo/-/issues/9", "labels": ["bug"], "assignees": [{"username": "bob"}]}"#;
/// let issue = parse_glab_issue_json(raw).unwrap();
/// assert_eq!(issue.number, 9);
/// assert_eq!(issue.state, "OPEN");
/// assert_eq!(issue.assignees, vec!["bob"]);
/// ```
pub fn parse_glab_issue_json(raw: &str) -> Result<IssueInfo, PrError> {
    let parsed: GlabIssueJson = serde_json::from_str(raw).map_err(|e| PrError::ParseError {
        message: e.to_string(),
    })?;
    Ok(glab_issue_to_info(parsed))
}

/// Parses JSON array output from `glab issue list --output json` into normalized [`IssueInfo`] records.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::parse_glab_issue_list_json;
///
/// let raw = r#"[{"iid": 3, "title": "Task", "description": "Body", "state": "opened", "web_url": "https://gitlab.com/acme/repo/-/issues/3", "labels": [], "assignees": []}]"#;
/// let issues = parse_glab_issue_list_json(raw).unwrap();
/// assert_eq!(issues.len(), 1);
/// assert_eq!(issues[0].number, 3);
/// ```
pub fn parse_glab_issue_list_json(raw: &str) -> Result<Vec<IssueInfo>, PrError> {
    let items: Vec<GlabIssueJson> = serde_json::from_str(raw).map_err(|e| PrError::ParseError {
        message: e.to_string(),
    })?;
    Ok(items.into_iter().map(glab_issue_to_info).collect())
}

const GH_ISSUE_FIELDS: &str = "number,title,body,state,url,labels,assignees";

impl IssueProvider for GhProvider {
    fn list_issues(
        &self,
        repo_root: &Path,
        filter: &IssueListFilter<'_>,
    ) -> Result<Vec<IssueInfo>, PrError> {
        let limit = if filter.limit == 0 { 30 } else { filter.limit };
        let limit_str = limit.to_string();
        let mut args: Vec<&str> = vec![
            "issue",
            "list",
            "--state",
            "open",
            "--limit",
            &limit_str,
            "--json",
            GH_ISSUE_FIELDS,
        ];
        if filter.mine {
            args.push("--assignee");
            args.push("@me");
        }
        if let Some(label) = filter.label {
            args.push("--label");
            args.push(label);
        }

        let output = run_cli("gh", GH_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("gh", &args, &stderr));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_gh_issue_list_json(&stdout)
    }

    fn get_issue(&self, repo_root: &Path, number: u64) -> Result<IssueInfo, PrError> {
        let num_str = number.to_string();
        let args = ["issue", "view", &num_str, "--json", GH_ISSUE_FIELDS];
        let output = run_cli("gh", GH_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("gh", &args, &stderr));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_gh_issue_json(&stdout)
    }

    fn open_issue(&self, repo_root: &Path, number: u64) -> Result<(), PrError> {
        let num_str = number.to_string();
        let args = ["issue", "view", &num_str, "--web"];
        let output = run_cli("gh", GH_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("gh", &args, &stderr));
        }
        Ok(())
    }
}

impl IssueProvider for GlabProvider {
    fn list_issues(
        &self,
        repo_root: &Path,
        filter: &IssueListFilter<'_>,
    ) -> Result<Vec<IssueInfo>, PrError> {
        let limit = if filter.limit == 0 { 30 } else { filter.limit };
        let limit_str = limit.to_string();
        let mut args: Vec<&str> = vec![
            "issue",
            "list",
            "--per-page",
            &limit_str,
            "--output",
            "json",
        ];
        if filter.mine {
            args.push("--assignee");
            args.push("@me");
        }
        if let Some(label) = filter.label {
            args.push("--label");
            args.push(label);
        }

        let output = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("glab", &args, &stderr));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_glab_issue_list_json(&stdout)
    }

    fn get_issue(&self, repo_root: &Path, number: u64) -> Result<IssueInfo, PrError> {
        let num_str = number.to_string();
        let args = ["issue", "view", &num_str, "--output", "json"];
        let output = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("glab", &args, &stderr));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_glab_issue_json(&stdout)
    }

    fn open_issue(&self, repo_root: &Path, number: u64) -> Result<(), PrError> {
        let num_str = number.to_string();
        let args = ["issue", "view", &num_str, "--web"];
        let output = run_cli("glab", GLAB_INSTALL_HINT, repo_root, &args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_cli_error("glab", &args, &stderr));
        }
        Ok(())
    }
}
