//! Terminal output and presentation formatting helpers.

use colored::*;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Display;

/// Model for rendering active worktree table rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeRow {
    pub slot: u32,
    pub branch: String,
    pub path: String,
    pub ports: String,
    pub commit: String,
}

/// Structured worktree item emitted by `git-claw list --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::WorktreeListItem;
/// use std::collections::BTreeMap;
///
/// let item = WorktreeListItem {
///     slot_id: 1,
///     name: "auth".to_string(),
///     branch: "feature/auth".to_string(),
///     path: "/tmp/wt/auth".to_string(),
///     ports: BTreeMap::from([("PORT_WEB".to_string(), 8001)]),
///     status: "active".to_string(),
///     issue_number: Some(42),
/// };
/// assert_eq!(item.slot_id, 1);
/// assert_eq!(item.issue_number, Some(42));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorktreeListItem {
    pub slot_id: u32,
    pub name: String,
    pub branch: String,
    pub path: String,
    pub ports: BTreeMap<String, u16>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue_number: Option<u64>,
}

/// Structured output emitted by `git-claw list --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::ListSummary;
///
/// let summary = ListSummary { worktrees: vec![] };
/// let json = serde_json::to_string(&summary).unwrap();
/// assert_eq!(json, "{\"worktrees\":[]}");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListSummary {
    pub worktrees: Vec<WorktreeListItem>,
}

/// Structured output emitted by `git-claw <type> start --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::StartSummary;
/// use std::collections::BTreeMap;
///
/// let summary = StartSummary {
///     slot_id: 1,
///     name: "auth".to_string(),
///     branch: "feature/auth".to_string(),
///     path: "/tmp/wt/auth".to_string(),
///     ports: BTreeMap::new(),
///     test_database: Some("test_repo_slot_1".to_string()),
/// };
/// assert_eq!(summary.slot_id, 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StartSummary {
    pub slot_id: u32,
    pub name: String,
    pub branch: String,
    pub path: String,
    pub ports: BTreeMap<String, u16>,
    pub test_database: Option<String>,
}

/// Structured output emitted by `git-claw finish --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::FinishSummary;
///
/// let summary = FinishSummary {
///     name: "auth".to_string(),
///     branch: "feature/auth".to_string(),
///     target_branch: "main".to_string(),
///     slot_id: Some(1),
///     primary_root: "/tmp/repo".to_string(),
///     remote_deleted: false,
/// };
/// assert_eq!(summary.target_branch, "main");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FinishSummary {
    pub name: String,
    pub branch: String,
    pub target_branch: String,
    pub slot_id: Option<u32>,
    pub primary_root: String,
    pub remote_deleted: bool,
}

/// Structured output emitted by `git-claw publish --json` and `git-claw <type> publish --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PublishSummary;
///
/// let summary = PublishSummary {
///     name: "auth".to_string(),
///     branch: "feature/auth".to_string(),
///     remote: "origin".to_string(),
/// };
/// assert_eq!(summary.remote, "origin");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishSummary {
    pub name: String,
    pub branch: String,
    pub remote: String,
}

/// Structured output emitted by `git-claw spike drop --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::DropSpikeSummary;
///
/// let summary = DropSpikeSummary {
///     name: "poc".to_string(),
///     branch: "spike/poc".to_string(),
///     slot_id: Some(1),
///     primary_root: "/tmp/repo".to_string(),
/// };
/// assert_eq!(summary.branch, "spike/poc");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DropSpikeSummary {
    pub name: String,
    pub branch: String,
    pub slot_id: Option<u32>,
    pub primary_root: String,
}

/// Structured output emitted by `git-claw init --yes --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::InitSummary;
/// use std::collections::BTreeMap;
///
/// let summary = InitSummary {
///     config_path: "/tmp/repo/.git-claw.toml".to_string(),
///     main_branch: "main".to_string(),
///     ports: BTreeMap::new(),
///     copy_files: vec![".env".to_string()],
///     environment_type: Some("pyenv".to_string()),
///     compose_file: Some("docker-compose.yml".to_string()),
/// };
/// assert_eq!(summary.main_branch, "main");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InitSummary {
    pub config_path: String,
    pub main_branch: String,
    pub ports: BTreeMap<String, u16>,
    pub copy_files: Vec<String>,
    pub environment_type: Option<String>,
    pub compose_file: Option<String>,
}

/// Structured output emitted by `git-claw pr create --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PrCreateSummary;
///
/// let summary = PrCreateSummary {
///     number: 42,
///     url: "https://github.com/acme/repo/pull/42".to_string(),
///     branch: "feature/auth".to_string(),
///     base: "main".to_string(),
///     state: "OPEN".to_string(),
///     draft: false,
///     already_existed: false,
/// };
/// assert_eq!(summary.number, 42);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrCreateSummary {
    pub number: u64,
    pub url: String,
    pub branch: String,
    pub base: String,
    pub state: String,
    pub draft: bool,
    pub already_existed: bool,
}

/// Structured PR status row emitted inside `git-claw pr status --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PrStatusItem;
///
/// let item = PrStatusItem {
///     name: "auth".to_string(),
///     branch: "feature/auth".to_string(),
///     number: Some(42),
///     url: Some("https://github.com/acme/repo/pull/42".to_string()),
///     state: "OPEN".to_string(),
///     review_decision: "APPROVED".to_string(),
///     checks_state: "PASSING".to_string(),
///     mergeable: "MERGEABLE".to_string(),
/// };
/// assert_eq!(item.state, "OPEN");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrStatusItem {
    pub name: String,
    pub branch: String,
    pub number: Option<u64>,
    pub url: Option<String>,
    pub state: String,
    pub review_decision: String,
    pub checks_state: String,
    pub mergeable: String,
}

/// Structured output emitted by `git-claw pr status --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PrStatusListSummary;
///
/// let summary = PrStatusListSummary { pull_requests: vec![] };
/// assert!(summary.pull_requests.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrStatusListSummary {
    pub pull_requests: Vec<PrStatusItem>,
}

/// Structured synced worktree record emitted inside `git-claw pr sync --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PrSyncedItem;
///
/// let item = PrSyncedItem {
///     name: "auth".to_string(),
///     branch: "feature/auth".to_string(),
///     number: 42,
///     url: "https://github.com/acme/repo/pull/42".to_string(),
///     slot_id: 1,
///     remote_deleted: true,
/// };
/// assert_eq!(item.slot_id, 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrSyncedItem {
    pub name: String,
    pub branch: String,
    pub number: u64,
    pub url: String,
    pub slot_id: u32,
    pub remote_deleted: bool,
}

/// Structured skipped worktree record emitted inside `git-claw pr sync --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PrSkippedItem;
///
/// let item = PrSkippedItem {
///     name: "wip".to_string(),
///     branch: "feature/wip".to_string(),
///     state: "OPEN".to_string(),
///     reason: "Pull request is still open".to_string(),
/// };
/// assert_eq!(item.state, "OPEN");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrSkippedItem {
    pub name: String,
    pub branch: String,
    pub state: String,
    pub reason: String,
}

/// Structured output emitted by `git-claw pr sync --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PrSyncSummary;
///
/// let summary = PrSyncSummary {
///     synced: vec![],
///     skipped: vec![],
///     main_pulled: false,
///     primary_root: "/tmp/repo".to_string(),
/// };
/// assert!(!summary.main_pulled);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrSyncSummary {
    pub synced: Vec<PrSyncedItem>,
    pub skipped: Vec<PrSkippedItem>,
    pub main_pulled: bool,
    pub primary_root: String,
}

/// Structured output emitted by `git-claw pr merge --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PrMergeSummary;
///
/// let summary = PrMergeSummary {
///     number: 42,
///     url: "https://github.com/acme/repo/pull/42".to_string(),
///     name: "auth".to_string(),
///     branch: "feature/auth".to_string(),
///     target_branch: "main".to_string(),
///     slot_id: Some(1),
///     primary_root: "/tmp/repo".to_string(),
///     remote_deleted: true,
///     main_pulled: true,
/// };
/// assert_eq!(summary.number, 42);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrMergeSummary {
    pub number: u64,
    pub url: String,
    pub name: String,
    pub branch: String,
    pub target_branch: String,
    pub slot_id: Option<u32>,
    pub primary_root: String,
    pub remote_deleted: bool,
    pub main_pulled: bool,
}

/// Structured PR/MR row emitted inside `git-claw pr list --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PrListItem;
///
/// let item = PrListItem {
///     number: 21,
///     title: "Add team PR review".to_string(),
///     author: "alice".to_string(),
///     branch: "feature/team-review".to_string(),
///     base: "main".to_string(),
///     state: "OPEN".to_string(),
///     review_decision: "REVIEW_REQUIRED".to_string(),
///     checks_state: "PASSING".to_string(),
///     url: "https://github.com/acme/repo/pull/21".to_string(),
/// };
/// assert_eq!(item.number, 21);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrListItem {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub branch: String,
    pub base: String,
    pub state: String,
    pub review_decision: String,
    pub checks_state: String,
    pub url: String,
}

/// Structured output emitted by `git-claw pr list --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PrListSummary;
///
/// let summary = PrListSummary { pull_requests: vec![] };
/// assert!(summary.pull_requests.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrListSummary {
    pub pull_requests: Vec<PrListItem>,
}

/// Structured output emitted by `git-claw pr checkout --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PrCheckoutSummary;
/// use std::collections::BTreeMap;
///
/// let summary = PrCheckoutSummary {
///     number: 21,
///     title: "Add team PR review".to_string(),
///     author: "alice".to_string(),
///     url: "https://github.com/acme/repo/pull/21".to_string(),
///     slot_id: 1,
///     name: "pr-21".to_string(),
///     branch: "feature/team-review".to_string(),
///     path: "/tmp/wt/pr-21".to_string(),
///     ports: BTreeMap::new(),
///     test_database: Some("test_repo_slot_1".to_string()),
/// };
/// assert_eq!(summary.number, 21);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrCheckoutSummary {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub url: String,
    pub slot_id: u32,
    pub name: String,
    pub branch: String,
    pub path: String,
    pub ports: BTreeMap<String, u16>,
    pub test_database: Option<String>,
}

/// Structured output emitted by `git-claw pr approve --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::PrApproveSummary;
///
/// let summary = PrApproveSummary {
///     number: 21,
///     url: "https://github.com/acme/repo/pull/21".to_string(),
///     branch: "feature/team-review".to_string(),
///     approved: true,
/// };
/// assert!(summary.approved);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrApproveSummary {
    pub number: u64,
    pub url: String,
    pub branch: String,
    pub approved: bool,
}

/// Structured forge issue row emitted inside `git-claw issue list --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::IssueListItem;
///
/// let item = IssueListItem {
///     number: 42,
///     title: "Fix login crash".to_string(),
///     state: "OPEN".to_string(),
///     labels: vec!["bug".to_string()],
///     assignees: vec!["alice".to_string()],
///     url: "https://github.com/acme/repo/issues/42".to_string(),
/// };
/// assert_eq!(item.number, 42);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IssueListItem {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
    pub url: String,
}

/// Structured output emitted by `git-claw issue list --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::IssueListSummary;
///
/// let summary = IssueListSummary { issues: vec![] };
/// assert!(summary.issues.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IssueListSummary {
    pub issues: Vec<IssueListItem>,
}

/// Structured output emitted by `git-claw issue view --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::IssueViewSummary;
///
/// let summary = IssueViewSummary {
///     number: 42,
///     title: "Fix login crash".to_string(),
///     state: "OPEN".to_string(),
///     labels: vec!["bug".to_string()],
///     assignees: vec!["alice".to_string()],
///     url: "https://github.com/acme/repo/issues/42".to_string(),
///     body: "Steps to reproduce".to_string(),
/// };
/// assert_eq!(summary.number, 42);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IssueViewSummary {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
    pub url: String,
    pub body: String,
}

/// Structured output emitted by `git-claw issue start --json`.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::IssueStartSummary;
/// use std::collections::BTreeMap;
///
/// let summary = IssueStartSummary {
///     slot_id: 1,
///     name: "42-fix-login".to_string(),
///     branch: "bugfix/42-fix-login".to_string(),
///     path: "/tmp/wt/42-fix-login".to_string(),
///     ports: BTreeMap::new(),
///     test_database: Some("test_repo_slot_1".to_string()),
///     issue_number: 42,
///     issue_title: "Fix login".to_string(),
///     issue_url: "https://github.com/acme/repo/issues/42".to_string(),
///     issue_labels: vec!["bug".to_string()],
///     issue_body: "Details".to_string(),
/// };
/// assert_eq!(summary.issue_number, 42);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IssueStartSummary {
    pub slot_id: u32,
    pub name: String,
    pub branch: String,
    pub path: String,
    pub ports: BTreeMap<String, u16>,
    pub test_database: Option<String>,
    pub issue_number: u64,
    pub issue_title: String,
    pub issue_url: String,
    pub issue_labels: Vec<String>,
    pub issue_body: String,
}

/// Serializes `value` as pretty-printed JSON and writes a single JSON document to stdout.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::{print_json, ListSummary};
///
/// let summary = ListSummary { worktrees: vec![] };
/// print_json(&summary).unwrap();
/// ```
pub fn print_json<T: Serialize>(value: &T) -> Result<(), serde_json::Error> {
    let json = serde_json::to_string_pretty(value)?;
    println!("{}", json);
    Ok(())
}

/// Print an error message to stderr with red prefix.
pub fn print_error<T: Display>(msg: T) {
    eprintln!("{} {}", "error:".red().bold(), msg);
}

/// Print a warning message to stderr with yellow prefix.
#[allow(dead_code)]
pub fn print_warning<T: Display>(msg: T) {
    eprintln!("{} {}", "warning:".yellow().bold(), msg);
}

/// Print a success message to stdout with green prefix.
#[allow(dead_code)]
pub fn print_success<T: Display>(msg: T) {
    println!("{} {}", "success:".green().bold(), msg);
}

/// Prints the active worktree slots in an aligned ASCII table.
pub fn print_worktree_table(rows: &[WorktreeRow]) {
    if rows.is_empty() {
        println!("No active worktrees found.");
        return;
    }

    let slot_header = "SLOT";
    let branch_header = "BRANCH";
    let path_header = "DIRECTORY";
    let ports_header = "PORTS";
    let commit_header = "COMMIT";

    let slot_w = rows
        .iter()
        .map(|r| r.slot.to_string().len())
        .max()
        .unwrap_or(0)
        .max(slot_header.len());

    let branch_w = rows
        .iter()
        .map(|r| r.branch.len())
        .max()
        .unwrap_or(0)
        .max(branch_header.len());

    let path_w = rows
        .iter()
        .map(|r| r.path.len())
        .max()
        .unwrap_or(0)
        .max(path_header.len());

    let ports_w = rows
        .iter()
        .map(|r| r.ports.len())
        .max()
        .unwrap_or(0)
        .max(ports_header.len());

    let commit_w = rows
        .iter()
        .map(|r| r.commit.len())
        .max()
        .unwrap_or(0)
        .max(commit_header.len());

    println!(
        "{:<slot_w$}  {:<branch_w$}  {:<path_w$}  {:<ports_w$}  {:<commit_w$}",
        slot_header.bold(),
        branch_header.bold(),
        path_header.bold(),
        ports_header.bold(),
        commit_header.bold(),
    );

    for r in rows {
        println!(
            "{:<slot_w$}  {:<branch_w$}  {:<path_w$}  {:<ports_w$}  {:<commit_w$}",
            r.slot.to_string().cyan(),
            r.branch.green(),
            r.path,
            r.ports.yellow(),
            r.commit.bright_black(),
        );
    }
}

/// Prints Pull Request / Merge Request statuses in an aligned ASCII table.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::{print_pr_status_table, PrStatusItem};
///
/// print_pr_status_table(&[PrStatusItem {
///     name: "auth".to_string(),
///     branch: "feature/auth".to_string(),
///     number: Some(12),
///     url: Some("https://github.com/acme/repo/pull/12".to_string()),
///     state: "OPEN".to_string(),
///     review_decision: "APPROVED".to_string(),
///     checks_state: "PASSING".to_string(),
///     mergeable: "MERGEABLE".to_string(),
/// }]);
/// ```
pub fn print_pr_status_table(items: &[PrStatusItem]) {
    if items.is_empty() {
        println!("No active non-spike worktrees found.");
        return;
    }

    let name_header = "WORKTREE";
    let branch_header = "BRANCH";
    let pr_header = "PR";
    let state_header = "STATE";
    let review_header = "REVIEW";
    let checks_header = "CHECKS";
    let mergeable_header = "MERGEABLE";
    let url_header = "URL";

    let pr_labels: Vec<String> = items
        .iter()
        .map(|i| {
            i.number
                .map(|n| format!("#{}", n))
                .unwrap_or_else(|| "-".to_string())
        })
        .collect();

    let url_labels: Vec<&str> = items
        .iter()
        .map(|i| i.url.as_deref().unwrap_or("-"))
        .collect();

    let name_w = items
        .iter()
        .map(|i| i.name.len())
        .max()
        .unwrap_or(0)
        .max(name_header.len());
    let branch_w = items
        .iter()
        .map(|i| i.branch.len())
        .max()
        .unwrap_or(0)
        .max(branch_header.len());
    let pr_w = pr_labels
        .iter()
        .map(|s| s.len())
        .max()
        .unwrap_or(0)
        .max(pr_header.len());
    let state_w = items
        .iter()
        .map(|i| i.state.len())
        .max()
        .unwrap_or(0)
        .max(state_header.len());
    let review_w = items
        .iter()
        .map(|i| i.review_decision.len())
        .max()
        .unwrap_or(0)
        .max(review_header.len());
    let checks_w = items
        .iter()
        .map(|i| i.checks_state.len())
        .max()
        .unwrap_or(0)
        .max(checks_header.len());
    let mergeable_w = items
        .iter()
        .map(|i| i.mergeable.len())
        .max()
        .unwrap_or(0)
        .max(mergeable_header.len());

    println!(
        "{:<name_w$}  {:<branch_w$}  {:<pr_w$}  {:<state_w$}  {:<review_w$}  {:<checks_w$}  {:<mergeable_w$}  {}",
        name_header.bold(),
        branch_header.bold(),
        pr_header.bold(),
        state_header.bold(),
        review_header.bold(),
        checks_header.bold(),
        mergeable_header.bold(),
        url_header.bold(),
    );

    for ((item, pr_str), url_str) in items.iter().zip(pr_labels.iter()).zip(url_labels.iter()) {
        let styled_state = match item.state.as_str() {
            "OPEN" => item.state.green(),
            "DRAFT" => item.state.yellow(),
            "MERGED" => item.state.magenta(),
            "CLOSED" => item.state.red(),
            _ => item.state.bright_black(),
        };
        let styled_checks = match item.checks_state.as_str() {
            "PASSING" => item.checks_state.green(),
            "PENDING" => item.checks_state.yellow(),
            "FAILING" => item.checks_state.red(),
            _ => item.checks_state.bright_black(),
        };

        println!(
            "{:<name_w$}  {:<branch_w$}  {:<pr_w$}  {:<state_w$}  {:<review_w$}  {:<checks_w$}  {:<mergeable_w$}  {}",
            item.name.cyan(),
            item.branch,
            pr_str,
            styled_state,
            item.review_decision,
            styled_checks,
            item.mergeable,
            url_str.bright_black(),
        );
    }
}

/// Prints repository Pull Requests / Merge Requests in an aligned ASCII table.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::{print_pr_list_table, PrListItem};
///
/// print_pr_list_table(&[PrListItem {
///     number: 21,
///     title: "Add team PR review".to_string(),
///     author: "alice".to_string(),
///     branch: "feature/team-review".to_string(),
///     base: "main".to_string(),
///     state: "OPEN".to_string(),
///     review_decision: "REVIEW_REQUIRED".to_string(),
///     checks_state: "PASSING".to_string(),
///     url: "https://github.com/acme/repo/pull/21".to_string(),
/// }]);
/// ```
pub fn print_pr_list_table(items: &[PrListItem]) {
    if items.is_empty() {
        println!("No pull requests found.");
        return;
    }

    let pr_header = "PR";
    let state_header = "STATE";
    let author_header = "AUTHOR";
    let branch_header = "BRANCH";
    let checks_header = "CHECKS";
    let review_header = "REVIEW";
    let title_header = "TITLE";

    let pr_labels: Vec<String> = items.iter().map(|i| format!("#{}", i.number)).collect();
    let author_labels: Vec<&str> = items
        .iter()
        .map(|i| {
            if i.author.is_empty() {
                "-"
            } else {
                i.author.as_str()
            }
        })
        .collect();

    let pr_w = pr_labels
        .iter()
        .map(|s| s.len())
        .max()
        .unwrap_or(0)
        .max(pr_header.len());
    let state_w = items
        .iter()
        .map(|i| i.state.len())
        .max()
        .unwrap_or(0)
        .max(state_header.len());
    let author_w = author_labels
        .iter()
        .map(|s| s.len())
        .max()
        .unwrap_or(0)
        .max(author_header.len());
    let branch_w = items
        .iter()
        .map(|i| i.branch.len())
        .max()
        .unwrap_or(0)
        .max(branch_header.len());
    let checks_w = items
        .iter()
        .map(|i| i.checks_state.len())
        .max()
        .unwrap_or(0)
        .max(checks_header.len());
    let review_w = items
        .iter()
        .map(|i| i.review_decision.len())
        .max()
        .unwrap_or(0)
        .max(review_header.len());

    println!(
        "{:<pr_w$}  {:<state_w$}  {:<author_w$}  {:<branch_w$}  {:<checks_w$}  {:<review_w$}  {}",
        pr_header.bold(),
        state_header.bold(),
        author_header.bold(),
        branch_header.bold(),
        checks_header.bold(),
        review_header.bold(),
        title_header.bold(),
    );

    for (idx, item) in items.iter().enumerate() {
        let styled_state = match item.state.as_str() {
            "OPEN" => item.state.green(),
            "DRAFT" => item.state.yellow(),
            "MERGED" => item.state.magenta(),
            "CLOSED" => item.state.red(),
            _ => item.state.bright_black(),
        };
        let styled_checks = match item.checks_state.as_str() {
            "PASSING" => item.checks_state.green(),
            "PENDING" => item.checks_state.yellow(),
            "FAILING" => item.checks_state.red(),
            _ => item.checks_state.bright_black(),
        };
        println!(
            "{:<pr_w$}  {:<state_w$}  {:<author_w$}  {:<branch_w$}  {:<checks_w$}  {:<review_w$}  {}",
            pr_labels[idx].cyan(),
            styled_state,
            author_labels[idx],
            item.branch,
            styled_checks,
            item.review_decision,
            item.title,
        );
    }
}

/// Prints open forge issues in an aligned ASCII table.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::{print_issue_list_table, IssueListItem};
///
/// print_issue_list_table(&[IssueListItem {
///     number: 42,
///     title: "Fix login crash".to_string(),
///     state: "OPEN".to_string(),
///     labels: vec!["bug".to_string()],
///     assignees: vec!["alice".to_string()],
///     url: "https://github.com/acme/repo/issues/42".to_string(),
/// }]);
/// ```
pub fn print_issue_list_table(items: &[IssueListItem]) {
    if items.is_empty() {
        println!("No open issues found.");
        return;
    }

    let num_header = "ISSUE";
    let state_header = "STATE";
    let labels_header = "LABELS";
    let assignees_header = "ASSIGNEES";
    let title_header = "TITLE";

    let num_labels: Vec<String> = items.iter().map(|i| format!("#{}", i.number)).collect();
    let label_strs: Vec<String> = items
        .iter()
        .map(|i| {
            if i.labels.is_empty() {
                "-".to_string()
            } else {
                i.labels.join(", ")
            }
        })
        .collect();
    let assignee_strs: Vec<String> = items
        .iter()
        .map(|i| {
            if i.assignees.is_empty() {
                "-".to_string()
            } else {
                i.assignees.join(", ")
            }
        })
        .collect();

    let num_w = num_labels
        .iter()
        .map(|s| s.len())
        .max()
        .unwrap_or(0)
        .max(num_header.len());
    let state_w = items
        .iter()
        .map(|i| i.state.len())
        .max()
        .unwrap_or(0)
        .max(state_header.len());
    let labels_w = label_strs
        .iter()
        .map(|s| s.len())
        .max()
        .unwrap_or(0)
        .max(labels_header.len());
    let assignees_w = assignee_strs
        .iter()
        .map(|s| s.len())
        .max()
        .unwrap_or(0)
        .max(assignees_header.len());

    println!(
        "{:<num_w$}  {:<state_w$}  {:<labels_w$}  {:<assignees_w$}  {}",
        num_header.bold(),
        state_header.bold(),
        labels_header.bold(),
        assignees_header.bold(),
        title_header.bold(),
    );

    for (idx, item) in items.iter().enumerate() {
        let styled_state = match item.state.as_str() {
            "OPEN" => item.state.green(),
            "CLOSED" => item.state.red(),
            _ => item.state.bright_black(),
        };
        println!(
            "{:<num_w$}  {:<state_w$}  {:<labels_w$}  {:<assignees_w$}  {}",
            num_labels[idx].cyan(),
            styled_state,
            label_strs[idx].yellow(),
            assignee_strs[idx].bright_black(),
            item.title,
        );
    }
}

/// Prints full details of a single forge issue in human-readable format.
///
/// # Examples
///
/// ```
/// use git_claw::cli::output::{print_issue_view, IssueViewSummary};
///
/// print_issue_view(&IssueViewSummary {
///     number: 42,
///     title: "Fix login crash".to_string(),
///     state: "OPEN".to_string(),
///     labels: vec!["bug".to_string()],
///     assignees: vec!["alice".to_string()],
///     url: "https://github.com/acme/repo/issues/42".to_string(),
///     body: "Steps to reproduce...".to_string(),
/// });
/// ```
pub fn print_issue_view(issue: &IssueViewSummary) {
    let styled_state = match issue.state.as_str() {
        "OPEN" => issue.state.green(),
        "CLOSED" => issue.state.red(),
        _ => issue.state.bright_black(),
    };
    println!(
        "{} {} [{}]",
        format!("#{}", issue.number).cyan().bold(),
        issue.title.bold(),
        styled_state
    );
    if !issue.url.is_empty() {
        println!("URL:       {}", issue.url.bright_black());
    }
    let labels = if issue.labels.is_empty() {
        "-".to_string()
    } else {
        issue.labels.join(", ")
    };
    let assignees = if issue.assignees.is_empty() {
        "-".to_string()
    } else {
        issue.assignees.join(", ")
    };
    println!("Labels:    {}", labels.yellow());
    println!("Assignees: {}", assignees);
    if !issue.body.trim().is_empty() {
        println!();
        println!("{}", issue.body.trim_end());
    }
}
