//! Forge issue orchestration (`list`, `view`, `start`) connecting GitHub/GitLab issues
//! directly into isolated `git-claw` worktree slots.

use crate::cli::output::{
    print_issue_list_table, print_issue_view, print_success, IssueListItem, IssueListSummary,
    IssueStartSummary, IssueViewSummary,
};
use crate::core::branch::{infer_branch_type_from_labels, slugify_issue_title, BranchType};
use crate::core::config::Config;
use crate::infra::git::{
    git_get_remotes, git_remote_url, resolve_git_common_dir, resolve_primary_repo_root,
    resolve_repo_name,
};
use crate::infra::lock::SlotLock;
use crate::infra::pr::{
    detect_forge_kind, issue_provider_for_forge, IssueListFilter, IssueProvider,
};
use crate::infra::registry::SlotRegistry;
use crate::workflow::error::WorkflowError;
use crate::workflow::start::{start_worktree_summary, StartOptions};
use std::path::{Path, PathBuf};

/// Options for listing open forge issues via [`issue_list`] or [`issue_list_with_provider`].
///
/// # Examples
///
/// ```
/// use git_claw::workflow::issue::IssueListOptions;
///
/// let opts = IssueListOptions {
///     mine: true,
///     label: Some("bug"),
///     limit: 20,
///     ..Default::default()
/// };
/// assert!(opts.mine);
/// assert_eq!(opts.limit, 20);
/// ```
#[derive(Debug, Clone)]
pub struct IssueListOptions<'a> {
    pub mine: bool,
    pub label: Option<&'a str>,
    pub limit: u32,
    pub remote: Option<&'a str>,
    pub repo_root: Option<&'a Path>,
}

impl Default for IssueListOptions<'_> {
    fn default() -> Self {
        Self {
            mine: false,
            label: None,
            limit: 30,
            remote: None,
            repo_root: None,
        }
    }
}

/// Options for viewing a single forge issue via [`issue_view`] or [`issue_view_with_provider`].
///
/// # Examples
///
/// ```
/// use git_claw::workflow::issue::IssueViewOptions;
///
/// let opts = IssueViewOptions {
///     number: 42,
///     web: false,
///     ..Default::default()
/// };
/// assert_eq!(opts.number, 42);
/// ```
#[derive(Debug, Clone, Default)]
pub struct IssueViewOptions<'a> {
    pub number: u64,
    pub remote: Option<&'a str>,
    pub web: bool,
    pub repo_root: Option<&'a Path>,
}

/// Options for starting an isolated worktree from a forge issue via [`issue_start`]
/// or [`issue_start_with_provider`].
///
/// # Examples
///
/// ```
/// use git_claw::core::branch::BranchType;
/// use git_claw::workflow::issue::IssueStartOptions;
///
/// let opts = IssueStartOptions {
///     number: 42,
///     branch_type: Some(BranchType::Bugfix),
///     ..Default::default()
/// };
/// assert_eq!(opts.number, 42);
/// ```
#[derive(Debug, Clone, Default)]
pub struct IssueStartOptions<'a> {
    pub number: u64,
    pub branch_type: Option<BranchType>,
    pub name: Option<&'a str>,
    pub isolated: bool,
    pub force: bool,
    pub remote: Option<&'a str>,
    pub repo_root: Option<&'a Path>,
}

fn load_repo_context(
    repo_root: Option<&Path>,
) -> Result<(PathBuf, PathBuf, Config), WorkflowError> {
    let toplevel = resolve_primary_repo_root(repo_root)?;
    let common_dir = resolve_git_common_dir(Some(&toplevel))?;
    let repo_name = resolve_repo_name(&toplevel);
    let config_path = toplevel.join(".git-claw.toml");
    let config = Config::load_or_default(&config_path, &repo_name)?;
    Ok((toplevel, common_dir, config))
}

fn resolve_remote_name(
    toplevel: &Path,
    config: &Config,
    remote_override: Option<&str>,
) -> Result<String, WorkflowError> {
    let remotes = git_get_remotes(toplevel)?;
    if remotes.is_empty() {
        return Err(WorkflowError::NoRemoteConfigured);
    }
    let remote = remote_override
        .map(|r| r.to_string())
        .or_else(|| config.remote().map(|r| r.to_string()))
        .unwrap_or_else(|| "origin".to_string());
    Ok(remote)
}

fn resolve_issue_provider_for_repo(
    toplevel: &Path,
    config: &Config,
    remote_override: Option<&str>,
) -> Result<Box<dyn IssueProvider>, WorkflowError> {
    if let Some(override_provider) = config.pr_provider() {
        let kind = detect_forge_kind("", Some(override_provider))?;
        return Ok(issue_provider_for_forge(kind));
    }

    let remote = resolve_remote_name(toplevel, config, remote_override)?;
    let remote_url = git_remote_url(toplevel, &remote)?;
    let kind = detect_forge_kind(&remote_url, None)?;
    Ok(issue_provider_for_forge(kind))
}

/// Lists open forge issues using an injected [`IssueProvider`] (read-only).
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::GhProvider;
/// use git_claw::workflow::issue::{issue_list_with_provider, IssueListOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = issue_list_with_provider(
///     IssueListOptions {
///         mine: true,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     &GhProvider,
///     true,
/// )?;
/// println!("Open issues: {}", summary.issues.len());
/// # Ok(())
/// # }
/// ```
pub fn issue_list_with_provider(
    options: IssueListOptions<'_>,
    provider: &dyn IssueProvider,
    quiet_stdout: bool,
) -> Result<IssueListSummary, WorkflowError> {
    let (toplevel, _, _) = load_repo_context(options.repo_root)?;
    let filter = IssueListFilter {
        mine: options.mine,
        label: options.label,
        limit: options.limit,
    };

    let raw_issues = provider.list_issues(&toplevel, &filter)?;
    let items: Vec<IssueListItem> = raw_issues
        .into_iter()
        .map(|issue| IssueListItem {
            number: issue.number,
            title: issue.title,
            state: issue.state,
            labels: issue.labels,
            assignees: issue.assignees,
            url: issue.url,
        })
        .collect();

    if !quiet_stdout {
        print_issue_list_table(&items);
    }

    Ok(IssueListSummary { issues: items })
}

/// Lists open forge issues using the auto-detected or configured forge provider.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::workflow::issue::{issue_list, IssueListOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = issue_list(
///     IssueListOptions {
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     true,
/// )?;
/// println!("Found {} issues", summary.issues.len());
/// # Ok(())
/// # }
/// ```
pub fn issue_list(
    options: IssueListOptions<'_>,
    quiet_stdout: bool,
) -> Result<IssueListSummary, WorkflowError> {
    let (toplevel, _, config) = load_repo_context(options.repo_root)?;
    let provider = resolve_issue_provider_for_repo(&toplevel, &config, options.remote)?;
    issue_list_with_provider(options, provider.as_ref(), quiet_stdout)
}

/// Inspects a single forge issue (or opens it in the browser when `options.web` is true)
/// using an injected [`IssueProvider`].
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::GhProvider;
/// use git_claw::workflow::issue::{issue_view_with_provider, IssueViewOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = issue_view_with_provider(
///     IssueViewOptions {
///         number: 42,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     &GhProvider,
///     true,
/// )?;
/// assert_eq!(summary.number, 42);
/// # Ok(())
/// # }
/// ```
pub fn issue_view_with_provider(
    options: IssueViewOptions<'_>,
    provider: &dyn IssueProvider,
    quiet_stdout: bool,
) -> Result<IssueViewSummary, WorkflowError> {
    let (toplevel, _, _) = load_repo_context(options.repo_root)?;
    let issue = provider.get_issue(&toplevel, options.number)?;

    let summary = IssueViewSummary {
        number: issue.number,
        title: issue.title,
        state: issue.state,
        labels: issue.labels,
        assignees: issue.assignees,
        url: issue.url,
        body: issue.body,
    };

    if options.web {
        provider.open_issue(&toplevel, options.number)?;
        if !quiet_stdout {
            if summary.url.is_empty() {
                print_success(format!("Opened issue #{} in browser", summary.number));
            } else {
                print_success(format!(
                    "Opened issue #{} in browser: {}",
                    summary.number, summary.url
                ));
            }
        }
    } else if !quiet_stdout {
        print_issue_view(&summary);
    }

    Ok(summary)
}

/// Inspects a single forge issue using the auto-detected or configured forge provider.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::workflow::issue::{issue_view, IssueViewOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = issue_view(
///     IssueViewOptions {
///         number: 42,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     true,
/// )?;
/// assert_eq!(summary.number, 42);
/// # Ok(())
/// # }
/// ```
pub fn issue_view(
    options: IssueViewOptions<'_>,
    quiet_stdout: bool,
) -> Result<IssueViewSummary, WorkflowError> {
    let (toplevel, _, config) = load_repo_context(options.repo_root)?;
    let provider = resolve_issue_provider_for_repo(&toplevel, &config, options.remote)?;
    issue_view_with_provider(options, provider.as_ref(), quiet_stdout)
}

/// Starts an isolated worktree linked to a forge issue using an injected [`IssueProvider`].
///
/// Rejects issues already tracked by an active worktree slot and rejects closed issues
/// unless `options.force` is true. Persists `issue_number` and `issue_title` atomically
/// on the newly created `SlotRecord`.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::GhProvider;
/// use git_claw::workflow::issue::{issue_start_with_provider, IssueStartOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = issue_start_with_provider(
///     IssueStartOptions {
///         number: 42,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     &GhProvider,
///     true,
/// )?;
/// assert_eq!(summary.issue_number, 42);
/// # Ok(())
/// # }
/// ```
pub fn issue_start_with_provider(
    options: IssueStartOptions<'_>,
    provider: &dyn IssueProvider,
    quiet_stdout: bool,
) -> Result<IssueStartSummary, WorkflowError> {
    let (toplevel, common_dir, _) = load_repo_context(options.repo_root)?;
    let lock_path = common_dir.join("claw/slots.lock");
    let registry_path = common_dir.join("claw/slots.json");

    // Pre-check existing active slots (after auto-GC of stale directories) before calling forge API
    {
        let _lock = SlotLock::acquire(&lock_path)?;
        let mut registry = SlotRegistry::load_or_empty(&registry_path)?;
        let _ = registry.auto_gc(&registry_path, Some(&toplevel), true);
        if let Some(existing) = registry.find_by_issue(options.number) {
            return Err(WorkflowError::ExecutionFailed(format!(
                "Issue #{} is already tracked by active worktree '{}' ('{}')",
                options.number, existing.name, existing.branch
            )));
        }
    }

    let issue = provider.get_issue(&toplevel, options.number)?;
    if issue.state.eq_ignore_ascii_case("closed") && !options.force {
        return Err(WorkflowError::ExecutionFailed(format!(
            "Issue #{} ('{}') is already closed; pass --force to start a worktree anyway",
            issue.number, issue.title
        )));
    }

    let branch_type = options
        .branch_type
        .unwrap_or_else(|| infer_branch_type_from_labels(&issue.labels));
    let leaf_name = match options.name {
        Some(custom) => custom.to_string(),
        None => slugify_issue_title(issue.number, &issue.title),
    };

    let start_summary = start_worktree_summary(
        StartOptions {
            branch_type,
            name: &leaf_name,
            isolated: options.isolated,
            repo_root: Some(&toplevel),
        },
        true,
    )?;

    // Persist issue metadata atomically on the newly allocated SlotRecord
    {
        let _lock = SlotLock::acquire(&lock_path)?;
        let mut registry = SlotRegistry::load_or_empty(&registry_path)?;
        if let Some(slot) = registry.find_by_id_mut(start_summary.slot_id) {
            slot.issue_number = Some(issue.number);
            slot.issue_title = Some(issue.title.clone());
        }
        registry.save_atomic(&registry_path)?;
    }

    if !quiet_stdout {
        print_success(format!(
            "Worktree '{}' started for issue #{} (Slot: {}, Branch: {}, Path: {})",
            start_summary.name,
            issue.number,
            start_summary.slot_id,
            start_summary.branch,
            start_summary.path
        ));
    }

    Ok(IssueStartSummary {
        slot_id: start_summary.slot_id,
        name: start_summary.name,
        branch: start_summary.branch,
        path: start_summary.path,
        ports: start_summary.ports,
        test_database: start_summary.test_database,
        issue_number: issue.number,
        issue_title: issue.title,
        issue_url: issue.url,
        issue_labels: issue.labels,
        issue_body: issue.body,
    })
}

/// Starts an isolated worktree linked to a forge issue using the auto-detected
/// or configured forge provider.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::workflow::issue::{issue_start, IssueStartOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = issue_start(
///     IssueStartOptions {
///         number: 42,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     true,
/// )?;
/// assert_eq!(summary.issue_number, 42);
/// # Ok(())
/// # }
/// ```
pub fn issue_start(
    options: IssueStartOptions<'_>,
    quiet_stdout: bool,
) -> Result<IssueStartSummary, WorkflowError> {
    let (toplevel, _, config) = load_repo_context(options.repo_root)?;
    let provider = resolve_issue_provider_for_repo(&toplevel, &config, options.remote)?;
    issue_start_with_provider(options, provider.as_ref(), quiet_stdout)
}
