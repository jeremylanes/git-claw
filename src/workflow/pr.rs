//! Pull Request / Merge Request lifecycle orchestration (`create`, `status`, `open`, `sync`, `merge`).
//!
//! Coordinates branch publishing, forge CLI operations (behind [`PrProvider`]),
//! safety guards, worktree teardown, slot release, and `main` fast-forward updates.

use crate::cli::output::{
    print_pr_list_table, print_pr_status_table, print_success, print_warning, PrApproveSummary,
    PrCheckoutSummary, PrCreateSummary, PrListItem, PrListSummary, PrMergeSummary, PrSkippedItem,
    PrStatusItem, PrStatusListSummary, PrSyncSummary, PrSyncedItem,
};
use crate::core::branch::validate_leaf_name;
use crate::core::config::{CacheStrategy, Config};
use crate::core::slot::allocate_lowest_slot;
use crate::infra::git::{
    git_branch_exists, git_current_branch, git_delete_branch_force, git_delete_remote_branch,
    git_fetch_refspec, git_get_remotes, git_head_oid, git_is_clean, git_is_worktree_dirty,
    git_pull_ff_only, git_push_upstream, git_remote_branch_exists, git_remote_url,
    git_worktree_prune, resolve_git_common_dir, resolve_primary_repo_root, resolve_repo_name,
};
use crate::infra::hook::{run_post_finish_hook_with_output, run_pre_pr_hook_with_output};
use crate::infra::lock::SlotLock;
use crate::infra::pr::{
    detect_forge_kind, provider_for_forge, CreatePrRequest, ForgeKind, MergePrRequest,
    MergeStrategy, PrListFilter, PrProvider, PrState, PrStatus,
};
use crate::infra::registry::{SlotRecord, SlotRegistry};
use crate::infra::worktree::{create_worktree_from_existing_branch, remove_worktree};
use crate::workflow::error::WorkflowError;
use crate::workflow::start::{initialize_worktree_environment, run_post_start_side_effects};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Options for creating (or reusing) a Pull Request from an active worktree.
///
/// # Examples
///
/// ```
/// use git_claw::workflow::pr::PrCreateOptions;
///
/// let opts = PrCreateOptions {
///     name: Some("auth"),
///     draft: true,
///     ..Default::default()
/// };
/// assert_eq!(opts.name, Some("auth"));
/// assert!(opts.draft);
/// ```
#[derive(Debug, Clone, Default)]
pub struct PrCreateOptions<'a> {
    pub name: Option<&'a str>,
    pub title: Option<&'a str>,
    pub body: Option<&'a str>,
    pub draft: bool,
    pub base: Option<&'a str>,
    pub remote: Option<&'a str>,
    pub web: bool,
    pub force: bool,
    pub repo_root: Option<&'a Path>,
}

/// Options for inspecting Pull Request status across one or all active worktrees.
///
/// # Examples
///
/// ```
/// use git_claw::workflow::pr::PrStatusOptions;
///
/// let opts = PrStatusOptions {
///     all: true,
///     ..Default::default()
/// };
/// assert!(opts.all);
/// ```
#[derive(Debug, Clone, Default)]
pub struct PrStatusOptions<'a> {
    pub name: Option<&'a str>,
    pub all: bool,
    pub remote: Option<&'a str>,
    pub repo_root: Option<&'a Path>,
}

/// Options for opening a worktree Pull Request in the browser.
///
/// # Examples
///
/// ```
/// use git_claw::workflow::pr::PrOpenOptions;
///
/// let opts = PrOpenOptions {
///     name: Some("auth"),
///     ..Default::default()
/// };
/// assert_eq!(opts.name, Some("auth"));
/// ```
#[derive(Debug, Clone, Default)]
pub struct PrOpenOptions<'a> {
    pub name: Option<&'a str>,
    pub remote: Option<&'a str>,
    pub repo_root: Option<&'a Path>,
}

/// Options for syncing merged Pull Requests and tearing down finished worktrees.
///
/// # Examples
///
/// ```
/// use git_claw::workflow::pr::PrSyncOptions;
///
/// let opts = PrSyncOptions {
///     all: true,
///     keep_remote: false,
///     force: false,
///     ..Default::default()
/// };
/// assert!(opts.all);
/// ```
#[derive(Debug, Clone, Default)]
pub struct PrSyncOptions<'a> {
    pub name: Option<&'a str>,
    pub all: bool,
    pub remote: Option<&'a str>,
    pub keep_remote: bool,
    pub force: bool,
    pub repo_root: Option<&'a Path>,
}

/// Options for merging a Pull Request on the forge and cleaning up its worktree atomically.
///
/// # Examples
///
/// ```
/// use git_claw::infra::pr::MergeStrategy;
/// use git_claw::workflow::pr::PrMergeOptions;
///
/// let opts = PrMergeOptions {
///     name: Some("auth"),
///     strategy: MergeStrategy::Squash,
///     ..Default::default()
/// };
/// assert_eq!(opts.strategy, MergeStrategy::Squash);
/// ```
#[derive(Debug, Clone, Default)]
pub struct PrMergeOptions<'a> {
    pub name: Option<&'a str>,
    pub strategy: MergeStrategy,
    pub remote: Option<&'a str>,
    pub keep_remote: bool,
    pub force: bool,
    pub repo_root: Option<&'a Path>,
}

/// Options for listing repository Pull Requests / Merge Requests across all authors.
///
/// # Examples
///
/// ```
/// use git_claw::workflow::pr::PrListOptions;
///
/// let opts = PrListOptions::default();
/// assert_eq!(opts.state, "open");
/// assert_eq!(opts.limit, 30);
/// ```
#[derive(Debug, Clone)]
pub struct PrListOptions<'a> {
    pub state: &'a str,
    pub limit: u32,
    pub remote: Option<&'a str>,
    pub repo_root: Option<&'a Path>,
}

impl Default for PrListOptions<'_> {
    fn default() -> Self {
        Self {
            state: "open",
            limit: 30,
            remote: None,
            repo_root: None,
        }
    }
}

/// Options for checking out a teammate's Pull Request / Merge Request into an isolated review worktree.
///
/// # Examples
///
/// ```
/// use git_claw::workflow::pr::PrCheckoutOptions;
///
/// let opts = PrCheckoutOptions {
///     number: 21,
///     name: None,
///     isolated: false,
///     remote: None,
///     repo_root: None,
/// };
/// assert_eq!(opts.number, 21);
/// ```
#[derive(Debug, Clone)]
pub struct PrCheckoutOptions<'a> {
    pub number: u64,
    pub name: Option<&'a str>,
    pub isolated: bool,
    pub remote: Option<&'a str>,
    pub repo_root: Option<&'a Path>,
}

/// Options for approving a Pull Request / Merge Request by number or from an active worktree.
///
/// # Examples
///
/// ```
/// use git_claw::workflow::pr::PrApproveOptions;
///
/// let opts = PrApproveOptions {
///     name: Some("21"),
///     comment: Some("LGTM"),
///     ..Default::default()
/// };
/// assert_eq!(opts.name, Some("21"));
/// ```
#[derive(Debug, Clone, Default)]
pub struct PrApproveOptions<'a> {
    pub name: Option<&'a str>,
    pub comment: Option<&'a str>,
    pub remote: Option<&'a str>,
    pub repo_root: Option<&'a Path>,
}

/// Parses a PR number argument formatted as `<num>` or `#<num>` into `Some(num)`.
///
/// # Examples
///
/// ```
/// use git_claw::workflow::pr::parse_pr_number_arg;
///
/// assert_eq!(parse_pr_number_arg("21"), Some(21));
/// assert_eq!(parse_pr_number_arg("#21"), Some(21));
/// assert_eq!(parse_pr_number_arg("auth"), None);
/// ```
pub fn parse_pr_number_arg(raw: &str) -> Option<u64> {
    raw.trim()
        .strip_prefix('#')
        .unwrap_or(raw.trim())
        .parse::<u64>()
        .ok()
        .filter(|&n| n > 0)
}

fn is_spike_slot(slot: &SlotRecord) -> bool {
    slot.branch_type == "spike" || slot.branch.starts_with("spike/")
}

fn lookup_pr_for_slot(
    provider: &dyn PrProvider,
    toplevel: &Path,
    slot: &SlotRecord,
) -> Result<Option<PrStatus>, WorkflowError> {
    if let Some(num) = slot.pr_number {
        match provider.get_pr_by_number(toplevel, num) {
            Ok(status) => Ok(Some(status)),
            Err(crate::infra::error::PrError::CommandFailed { ref message, .. })
                if {
                    let lower = message.to_ascii_lowercase();
                    lower.contains("not found")
                        || lower.contains("no pull requests found")
                        || lower.contains("could not resolve")
                        || lower.contains("no merge request")
                } =>
            {
                Ok(None)
            }
            Err(err) => Err(WorkflowError::Pr(err)),
        }
    } else {
        Ok(provider.get_pr_status(toplevel, &slot.branch)?)
    }
}

fn build_hook_env(slot: &SlotRecord) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    env.insert("CLAW_SLOT_ID".to_string(), slot.id.to_string());
    env.insert("CLAW_WORKTREE_NAME".to_string(), slot.name.clone());
    env.insert("CLAW_WORKTREE_PATH".to_string(), slot.path.clone());
    env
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

fn resolve_provider_for_repo(
    toplevel: &Path,
    config: &Config,
    remote_override: Option<&str>,
) -> Result<Box<dyn PrProvider>, WorkflowError> {
    if let Some(override_provider) = config.pr_provider() {
        let kind = detect_forge_kind("", Some(override_provider))?;
        return Ok(provider_for_forge(kind));
    }

    let remote = resolve_remote_name(toplevel, config, remote_override)?;
    let remote_url = git_remote_url(toplevel, &remote)?;
    let kind = detect_forge_kind(&remote_url, None)?;
    Ok(provider_for_forge(kind))
}

fn find_slot_matching_dir<'a>(registry: &'a SlotRegistry, dir: &Path) -> Option<&'a SlotRecord> {
    let canonical_dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    registry.slots.iter().find(|s| {
        let p = PathBuf::from(&s.path);
        let canonical_p = p.canonicalize().unwrap_or(p);
        canonical_dir == canonical_p || canonical_dir.starts_with(&canonical_p)
    })
}

fn effective_lookup_dir(repo_root: Option<&Path>) -> PathBuf {
    repo_root
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
}

fn resolve_target_slot<'a>(
    registry: &'a SlotRegistry,
    name: Option<&str>,
    repo_root: Option<&Path>,
) -> Result<&'a SlotRecord, WorkflowError> {
    match name {
        Some(target_name) => registry
            .slots
            .iter()
            .find(|s| s.name == target_name || s.branch == target_name)
            .ok_or_else(|| WorkflowError::WorktreeNotFound(target_name.to_string())),
        None => {
            let dir = effective_lookup_dir(repo_root);
            find_slot_matching_dir(registry, &dir).ok_or_else(|| {
                let canonical = dir.canonicalize().unwrap_or(dir);
                WorkflowError::CannotInferWorktree(canonical.to_string_lossy().to_string())
            })
        }
    }
}

fn contains_issue_closing_reference(body: &str, issue_number: u64) -> bool {
    const KEYWORDS: &[&str] = &[
        "closes", "closed", "close", "fixes", "fixed", "fix", "resolves", "resolved", "resolve",
    ];
    let lower = body.to_ascii_lowercase();
    let target = format!("#{}", issue_number);
    let bytes = lower.as_bytes();

    for keyword in KEYWORDS {
        let mut search_start = 0;
        while let Some(rel_idx) = lower[search_start..].find(keyword) {
            let start = search_start + rel_idx;
            let end = start + keyword.len();
            search_start = end;

            if start > 0 {
                let prev = bytes[start - 1];
                if prev.is_ascii_alphanumeric() || prev == b'_' {
                    continue;
                }
            }

            let rest = &lower[end..];
            let after_colon = rest.strip_prefix(':').unwrap_or(rest);
            let ws_trimmed = after_colon.trim_start_matches([' ', '\t']);
            if ws_trimmed.len() == after_colon.len() {
                continue;
            }

            if let Some(after_target) = ws_trimmed.strip_prefix(&target) {
                let next_is_digit = after_target
                    .as_bytes()
                    .first()
                    .map(|b| b.is_ascii_digit())
                    .unwrap_or(false);
                if !next_is_digit {
                    return true;
                }
            }
        }
    }

    false
}

/// Ensures a PR body contains a forge closing reference (`Closes #<issue_number>`).
///
/// Returns the original body unchanged if it already includes a closing keyword
/// (`close`/`closes`/`closed`, `fix`/`fixes`/`fixed`, `resolve`/`resolves`/`resolved`,
/// case-insensitive) targeting `#<issue_number>`. Otherwise appends `\n\nCloses #<issue_number>`
/// to a non-empty body or returns `Closes #<issue_number>` when the body is absent/blank.
///
/// # Examples
///
/// ```
/// use git_claw::workflow::pr::ensure_issue_closing_reference;
///
/// assert_eq!(ensure_issue_closing_reference(None, 42), "Closes #42");
/// assert_eq!(
///     ensure_issue_closing_reference(Some("Add OAuth"), 42),
///     "Add OAuth\n\nCloses #42"
/// );
/// assert_eq!(
///     ensure_issue_closing_reference(Some("Fixes #42"), 42),
///     "Fixes #42"
/// );
/// ```
pub fn ensure_issue_closing_reference(body: Option<&str>, issue_number: u64) -> String {
    match body {
        Some(raw) if !raw.trim().is_empty() => {
            if contains_issue_closing_reference(raw, issue_number) {
                raw.to_string()
            } else {
                format!("{}\n\nCloses #{}", raw.trim_end(), issue_number)
            }
        }
        _ => format!("Closes #{}", issue_number),
    }
}

/// Creates (or reuses an existing open/draft) Pull Request using the injected `provider`.
///
/// Rejects `spike/` worktrees, enforces `[hooks].pre_pr` unless `options.force` is true,
/// pushes the branch with upstream tracking, and returns a structured [`PrCreateSummary`].
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::GhProvider;
/// use git_claw::workflow::pr::{pr_create_with_provider, PrCreateOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_create_with_provider(
///     PrCreateOptions {
///         name: Some("auth"),
///         draft: true,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     &GhProvider,
///     true,
/// )?;
/// assert!(!summary.url.is_empty());
/// # Ok(())
/// # }
/// ```
pub fn pr_create_with_provider(
    options: PrCreateOptions<'_>,
    provider: &dyn PrProvider,
    quiet_stdout: bool,
) -> Result<PrCreateSummary, WorkflowError> {
    let (toplevel, common_dir, config) = load_repo_context(options.repo_root)?;
    let registry_path = common_dir.join("claw/slots.json");
    let registry = SlotRegistry::load_or_empty(&registry_path)?;

    let slot = resolve_target_slot(&registry, options.name, options.repo_root)?.clone();
    if is_spike_slot(&slot) {
        return Err(WorkflowError::ExecutionFailed(format!(
            "Cannot create a pull request for spike worktree '{}' ('{}'); spike branches are disposable",
            slot.name, slot.branch
        )));
    }

    let worktree_path = PathBuf::from(&slot.path);
    if !worktree_path.exists() || !git_branch_exists(&toplevel, &slot.branch)? {
        return Err(WorkflowError::WorktreeNotFound(slot.name));
    }

    let hook_env = build_hook_env(&slot);
    run_pre_pr_hook_with_output(
        config.hooks.pre_pr.as_deref(),
        &worktree_path,
        &hook_env,
        options.force,
        quiet_stdout,
    )?;

    let remote = resolve_remote_name(&toplevel, &config, options.remote)?;
    git_push_upstream(&worktree_path, &remote, &slot.branch)?;

    let base = options.base.unwrap_or_else(|| config.main_branch());

    if let Some(existing) = provider.get_pr_status(&toplevel, &slot.branch)? {
        if matches!(existing.state, PrState::Open | PrState::Draft) {
            if options.web {
                provider.open_pr(&toplevel, &slot.branch)?;
            }
            if !quiet_stdout {
                print_success(format!(
                    "Pull request #{} already exists for '{}': {}",
                    existing.number, slot.branch, existing.url
                ));
            }
            return Ok(PrCreateSummary {
                number: existing.number,
                url: existing.url,
                branch: slot.branch,
                base: if existing.base.is_empty() {
                    base.to_string()
                } else {
                    existing.base
                },
                state: existing.state.to_string(),
                draft: existing.state == PrState::Draft,
                already_existed: true,
            });
        }
    }

    let effective_body: Option<String> = match slot.issue_number {
        Some(issue_num) => Some(ensure_issue_closing_reference(options.body, issue_num)),
        None => options.body.map(|b| b.to_string()),
    };
    let effective_title: Option<&str> = options.title.or_else(|| {
        if slot.issue_number.is_some() {
            slot.issue_title.as_deref().filter(|t| !t.trim().is_empty())
        } else {
            None
        }
    });

    let info = provider.create_pr(&CreatePrRequest {
        repo_root: &worktree_path,
        branch: &slot.branch,
        base,
        title: effective_title,
        body: effective_body.as_deref(),
        draft: options.draft,
    })?;

    if options.web {
        provider.open_pr(&toplevel, &slot.branch)?;
    }

    if !quiet_stdout {
        print_success(format!(
            "Pull request #{} created for '{}' -> '{}': {}",
            info.number, info.branch, info.base, info.url
        ));
    }

    Ok(PrCreateSummary {
        number: info.number,
        url: info.url,
        branch: info.branch,
        base: info.base,
        state: info.state.to_string(),
        draft: info.draft,
        already_existed: false,
    })
}

/// Creates (or reuses) a Pull Request using the auto-detected or configured forge provider.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::workflow::pr::{pr_create, PrCreateOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_create(
///     PrCreateOptions {
///         name: Some("auth"),
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     true,
/// )?;
/// assert_eq!(summary.branch, "feature/auth");
/// # Ok(())
/// # }
/// ```
pub fn pr_create(
    options: PrCreateOptions<'_>,
    quiet_stdout: bool,
) -> Result<PrCreateSummary, WorkflowError> {
    let (toplevel, _, config) = load_repo_context(options.repo_root)?;
    let provider = resolve_provider_for_repo(&toplevel, &config, options.remote)?;
    pr_create_with_provider(options, provider.as_ref(), quiet_stdout)
}

/// Inspects Pull Request status (read-only) for one or all active non-spike worktrees.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::GhProvider;
/// use git_claw::workflow::pr::{pr_status_with_provider, PrStatusOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_status_with_provider(
///     PrStatusOptions {
///         all: true,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     &GhProvider,
///     true,
/// )?;
/// println!("Tracked PRs: {}", summary.pull_requests.len());
/// # Ok(())
/// # }
/// ```
pub fn pr_status_with_provider(
    options: PrStatusOptions<'_>,
    provider: &dyn PrProvider,
    quiet_stdout: bool,
) -> Result<PrStatusListSummary, WorkflowError> {
    let (toplevel, common_dir, _) = load_repo_context(options.repo_root)?;
    let registry_path = common_dir.join("claw/slots.json");
    let registry = SlotRegistry::load_or_empty(&registry_path)?;

    let targets: Vec<SlotRecord> = if options.all {
        registry
            .slots
            .iter()
            .filter(|s| !is_spike_slot(s))
            .cloned()
            .collect()
    } else if let Some(target_name) = options.name {
        let slot = resolve_target_slot(&registry, Some(target_name), options.repo_root)?;
        vec![slot.clone()]
    } else {
        let dir = effective_lookup_dir(options.repo_root);
        if let Some(active) = find_slot_matching_dir(&registry, &dir) {
            vec![active.clone()]
        } else {
            registry
                .slots
                .iter()
                .filter(|s| !is_spike_slot(s))
                .cloned()
                .collect()
        }
    };

    let mut items = Vec::with_capacity(targets.len());
    for slot in targets {
        let status = lookup_pr_for_slot(provider, &toplevel, &slot)?;
        let item = match status {
            Some(st) => PrStatusItem {
                name: slot.name,
                branch: slot.branch,
                number: Some(st.number),
                url: Some(st.url),
                state: st.state.to_string(),
                review_decision: st.review_decision.to_string(),
                checks_state: st.checks_state.to_string(),
                mergeable: st.mergeable.to_string(),
            },
            None => PrStatusItem {
                name: slot.name,
                branch: slot.branch,
                number: None,
                url: None,
                state: "NONE".to_string(),
                review_decision: "NONE".to_string(),
                checks_state: "NONE".to_string(),
                mergeable: "UNKNOWN".to_string(),
            },
        };
        items.push(item);
    }

    if !quiet_stdout {
        print_pr_status_table(&items);
    }

    Ok(PrStatusListSummary {
        pull_requests: items,
    })
}

/// Inspects Pull Request status using the auto-detected or configured forge provider.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::workflow::pr::{pr_status, PrStatusOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_status(
///     PrStatusOptions {
///         all: true,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     true,
/// )?;
/// assert!(summary.pull_requests.is_empty() || !summary.pull_requests[0].name.is_empty());
/// # Ok(())
/// # }
/// ```
pub fn pr_status(
    options: PrStatusOptions<'_>,
    quiet_stdout: bool,
) -> Result<PrStatusListSummary, WorkflowError> {
    let (toplevel, _, config) = load_repo_context(options.repo_root)?;
    let provider = resolve_provider_for_repo(&toplevel, &config, options.remote)?;
    pr_status_with_provider(options, provider.as_ref(), quiet_stdout)
}

/// Opens the Pull Request associated with a worktree in the browser via the injected `provider`.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::GhProvider;
/// use git_claw::workflow::pr::{pr_open_with_provider, PrOpenOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// pr_open_with_provider(
///     PrOpenOptions {
///         name: Some("auth"),
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     &GhProvider,
/// )?;
/// # Ok(())
/// # }
/// ```
pub fn pr_open_with_provider(
    options: PrOpenOptions<'_>,
    provider: &dyn PrProvider,
) -> Result<(), WorkflowError> {
    let (toplevel, common_dir, _) = load_repo_context(options.repo_root)?;
    let registry_path = common_dir.join("claw/slots.json");
    let registry = SlotRegistry::load_or_empty(&registry_path)?;

    if let Some(num) = options.name.and_then(parse_pr_number_arg) {
        provider.open_pr_by_number(&toplevel, num)?;
        return Ok(());
    }

    let slot = resolve_target_slot(&registry, options.name, options.repo_root)?;
    if let Some(num) = slot.pr_number {
        provider.open_pr_by_number(&toplevel, num)?;
    } else {
        provider.open_pr(&toplevel, &slot.branch)?;
    }
    Ok(())
}

/// Opens the Pull Request associated with a worktree using the auto-detected or configured forge provider.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::workflow::pr::{pr_open, PrOpenOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// pr_open(PrOpenOptions {
///     name: Some("auth"),
///     repo_root: Some(Path::new(".")),
///     ..Default::default()
/// })?;
/// # Ok(())
/// # }
/// ```
pub fn pr_open(options: PrOpenOptions<'_>) -> Result<(), WorkflowError> {
    let (toplevel, _, config) = load_repo_context(options.repo_root)?;
    let provider = resolve_provider_for_repo(&toplevel, &config, options.remote)?;
    pr_open_with_provider(options, provider.as_ref())
}

fn normalize_rel_path(path: &str) -> String {
    path.replace('\\', "/")
        .trim_start_matches("./")
        .trim_end_matches('/')
        .to_string()
}

fn path_matches_entry(rel_path: &str, entry: &str) -> bool {
    let normalized_entry = normalize_rel_path(entry);
    if normalized_entry.is_empty() {
        return false;
    }
    rel_path == normalized_entry
        || rel_path
            .strip_prefix(&normalized_entry)
            .map(|rest| rest.starts_with('/'))
            .unwrap_or(false)
}

fn is_claw_generated_untracked(path: &str, config: &Config) -> bool {
    let normalized = normalize_rel_path(path);
    if normalized == ".env.worktree" || normalized == "docker-compose.override.yml" {
        return true;
    }

    if let Some(ref compose_file) = config.docker.compose_file {
        if let Some(parent) = Path::new(compose_file).parent() {
            if parent != Path::new("") {
                let sub_override = normalize_rel_path(
                    &parent.join("docker-compose.override.yml").to_string_lossy(),
                );
                if normalized == sub_override {
                    return true;
                }
            }
        }
    }

    if config
        .files
        .copy
        .iter()
        .any(|declared| path_matches_entry(&normalized, declared))
    {
        return true;
    }

    if config
        .environment
        .copy_files
        .iter()
        .any(|declared| path_matches_entry(&normalized, declared))
    {
        return true;
    }

    if matches!(
        normalized.as_str(),
        ".python-version" | ".node-version" | ".nvmrc" | ".envrc"
    ) {
        return true;
    }

    if config
        .cache
        .directories
        .iter()
        .any(|declared| path_matches_entry(&normalized, declared))
    {
        return true;
    }

    if config.cache.strategy == CacheStrategy::Shared && path_matches_entry(&normalized, ".venv") {
        return true;
    }

    false
}

fn has_user_uncommitted_changes(
    worktree_path: &Path,
    config: &Config,
) -> Result<bool, WorkflowError> {
    if !git_is_worktree_dirty(worktree_path)? {
        return Ok(false);
    }

    let output = Command::new("git")
        .current_dir(worktree_path)
        .args(["status", "--porcelain", "-uall"])
        .output()?;

    if !output.status.success() {
        return Ok(true);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(untracked) = line.strip_prefix("?? ") {
            let clean_path = untracked.trim().trim_matches('"');
            if is_claw_generated_untracked(clean_path, config) {
                continue;
            }
            return Ok(true);
        }
        return Ok(true);
    }

    Ok(false)
}

fn oids_match(local_oid: &str, remote_sha: &str) -> bool {
    let local = local_oid.trim().to_ascii_lowercase();
    let remote = remote_sha.trim().to_ascii_lowercase();
    if local == remote {
        return true;
    }
    remote.len() >= 7 && (local.starts_with(&remote) || remote.starts_with(&local))
}

fn check_sync_safety_guards(
    worktree_path: &Path,
    slot: &SlotRecord,
    config: &Config,
    expected_head_sha: Option<&str>,
    force: bool,
) -> Result<(), WorkflowError> {
    if force || !worktree_path.exists() {
        return Ok(());
    }

    if has_user_uncommitted_changes(worktree_path, config)? {
        return Err(WorkflowError::ExecutionFailed(format!(
            "Worktree '{}' ('{}') has uncommitted modifications; commit/stash them or pass --force to clean up anyway",
            slot.name, slot.branch
        )));
    }

    if let Some(sha) = expected_head_sha.filter(|s| !s.trim().is_empty()) {
        let local_oid = git_head_oid(worktree_path)?;
        if !oids_match(&local_oid, sha) {
            return Err(WorkflowError::ExecutionFailed(format!(
                "Worktree '{}' local HEAD ({}) differs from PR HEAD ({}); unpushed or post-merge local commits exist (push first or pass --force to override)",
                slot.name, local_oid, sha
            )));
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn cleanup_merged_worktree(
    toplevel: &Path,
    common_dir: &Path,
    config: &Config,
    slot: &SlotRecord,
    remote_opt: Option<&str>,
    keep_remote: bool,
    force: bool,
    expected_head_sha: Option<&str>,
    quiet_stdout: bool,
) -> Result<bool, WorkflowError> {
    let worktree_path = PathBuf::from(&slot.path);
    check_sync_safety_guards(&worktree_path, slot, config, expected_head_sha, force)?;

    let registry_path = common_dir.join("claw/slots.json");
    let lock_path = common_dir.join("claw/slots.lock");
    let _lock = SlotLock::acquire(&lock_path)?;
    let mut registry = SlotRegistry::load_or_empty(&registry_path)?;

    if worktree_path.exists() {
        remove_worktree(toplevel, &worktree_path, true)?;
    } else {
        let _ = git_worktree_prune(Some(toplevel));
    }

    if git_branch_exists(toplevel, &slot.branch)? {
        git_delete_branch_force(toplevel, &slot.branch)?;
    }

    let mut remote_deleted = false;
    if !keep_remote {
        if let Some(remote) = remote_opt {
            match git_remote_branch_exists(toplevel, remote, &slot.branch) {
                Ok(true) => {
                    if let Err(e) = git_delete_remote_branch(toplevel, remote, &slot.branch) {
                        print_warning(format!(
                            "Failed to delete remote branch '{}' from '{}': {}",
                            slot.branch, remote, e
                        ));
                    } else {
                        remote_deleted = true;
                        if !quiet_stdout {
                            print_success(format!(
                                "Remote branch '{}' deleted from '{}'",
                                slot.branch, remote
                            ));
                        }
                    }
                }
                Ok(false) => {}
                Err(e) => {
                    print_warning(format!(
                        "Could not check remote branch '{}' on '{}': {}",
                        slot.branch, remote, e
                    ));
                }
            }
        }
    }

    registry.remove_by_id(slot.id);
    registry.save_atomic(&registry_path)?;
    drop(_lock);

    let _ = std::fs::write(
        "/tmp/.git_claw_target_cd",
        toplevel.to_string_lossy().as_bytes(),
    );

    let hook_env = build_hook_env(slot);
    let _ = run_post_finish_hook_with_output(
        config.hooks.post_finish.as_deref(),
        toplevel,
        &hook_env,
        quiet_stdout,
    );

    Ok(remote_deleted)
}

fn pull_main_branch_safely(
    toplevel: &Path,
    config: &Config,
    remote_opt: Option<&str>,
    quiet_stdout: bool,
) -> bool {
    let Some(remote) = remote_opt else {
        return false;
    };
    let main_branch = config.main_branch();

    match git_current_branch(toplevel) {
        Ok(Some(ref current)) if current == main_branch => {}
        Ok(Some(other)) => {
            print_warning(format!(
                "Primary repository is on '{}' instead of '{}'; skipping `git pull --ff-only`",
                other, main_branch
            ));
            return false;
        }
        Ok(None) => {
            print_warning(format!(
                "Primary repository is in detached HEAD state; skipping `git pull --ff-only` on '{}'",
                main_branch
            ));
            return false;
        }
        Err(e) => {
            print_warning(format!(
                "Could not determine current branch in primary repository: {}",
                e
            ));
            return false;
        }
    }

    match git_is_clean(toplevel) {
        Ok(true) => {}
        Ok(false) => {
            print_warning(format!(
                "Primary repository has uncommitted changes; skipping `git pull --ff-only` on '{}'",
                main_branch
            ));
            return false;
        }
        Err(e) => {
            print_warning(format!(
                "Could not check working tree cleanliness in primary repository: {}",
                e
            ));
            return false;
        }
    }

    match git_pull_ff_only(toplevel, remote, main_branch) {
        Ok(()) => {
            if !quiet_stdout {
                print_success(format!(
                    "Fast-forwarded '{}' from '{}'",
                    main_branch, remote
                ));
            }
            true
        }
        Err(e) => {
            print_warning(format!(
                "Could not fast-forward '{}' from '{}': {}",
                main_branch, remote, e
            ));
            false
        }
    }
}

fn resolve_optional_remote(
    toplevel: &Path,
    config: &Config,
    remote_override: Option<&str>,
) -> Option<String> {
    let remotes = git_get_remotes(toplevel).unwrap_or_default();
    if remotes.is_empty() {
        return None;
    }
    let candidate = remote_override
        .map(|r| r.to_string())
        .or_else(|| config.remote().map(|r| r.to_string()))
        .unwrap_or_else(|| "origin".to_string());
    if remotes.iter().any(|r| r == &candidate) {
        Some(candidate)
    } else {
        None
    }
}

/// Syncs merged Pull Requests using the injected `provider`, tearing down merged worktrees
/// and fast-forwarding `main`.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::GhProvider;
/// use git_claw::workflow::pr::{pr_sync_with_provider, PrSyncOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_sync_with_provider(
///     PrSyncOptions {
///         all: true,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     &GhProvider,
///     true,
/// )?;
/// println!("Synced {} worktrees", summary.synced.len());
/// # Ok(())
/// # }
/// ```
pub fn pr_sync_with_provider(
    options: PrSyncOptions<'_>,
    provider: &dyn PrProvider,
    quiet_stdout: bool,
) -> Result<PrSyncSummary, WorkflowError> {
    let (toplevel, common_dir, config) = load_repo_context(options.repo_root)?;
    let registry_path = common_dir.join("claw/slots.json");
    let registry = SlotRegistry::load_or_empty(&registry_path)?;

    let (is_batch_mode, targets): (bool, Vec<SlotRecord>) = if options.all {
        (
            true,
            registry
                .slots
                .iter()
                .filter(|s| !is_spike_slot(s))
                .cloned()
                .collect(),
        )
    } else if let Some(target_name) = options.name {
        let slot = resolve_target_slot(&registry, Some(target_name), options.repo_root)?;
        (false, vec![slot.clone()])
    } else {
        let dir = effective_lookup_dir(options.repo_root);
        if let Some(active) = find_slot_matching_dir(&registry, &dir) {
            (false, vec![active.clone()])
        } else {
            (
                true,
                registry
                    .slots
                    .iter()
                    .filter(|s| !is_spike_slot(s))
                    .cloned()
                    .collect(),
            )
        }
    };

    let remote_opt = resolve_optional_remote(&toplevel, &config, options.remote);
    let mut synced = Vec::new();
    let mut skipped = Vec::new();

    for slot in targets {
        let status = lookup_pr_for_slot(provider, &toplevel, &slot)?;
        match status {
            Some(pr) if pr.state == PrState::Merged => {
                let expected_sha = if pr.head_sha.is_empty() {
                    None
                } else {
                    Some(pr.head_sha.as_str())
                };
                match cleanup_merged_worktree(
                    &toplevel,
                    &common_dir,
                    &config,
                    &slot,
                    remote_opt.as_deref(),
                    options.keep_remote,
                    options.force,
                    expected_sha,
                    quiet_stdout,
                ) {
                    Ok(remote_deleted) => {
                        if !quiet_stdout {
                            print_success(format!(
                                "Synced merged PR #{} for '{}' (Slot {}) and removed worktree",
                                pr.number, slot.name, slot.id
                            ));
                        }
                        synced.push(PrSyncedItem {
                            name: slot.name,
                            branch: slot.branch,
                            number: pr.number,
                            url: pr.url,
                            slot_id: slot.id,
                            remote_deleted,
                        });
                    }
                    Err(err) if is_batch_mode => {
                        let reason = err.to_string();
                        print_warning(format!("Skipping '{}': {}", slot.name, reason));
                        skipped.push(PrSkippedItem {
                            name: slot.name,
                            branch: slot.branch,
                            state: "MERGED".to_string(),
                            reason,
                        });
                    }
                    Err(err) => return Err(err),
                }
            }
            Some(pr) if pr.state == PrState::Closed => {
                let reason = format!("Pull request #{} was closed without merging", pr.number);
                print_warning(format!(
                    "Worktree '{}' ('{}'): {}; leaving worktree untouched",
                    slot.name, slot.branch, reason
                ));
                skipped.push(PrSkippedItem {
                    name: slot.name,
                    branch: slot.branch,
                    state: "CLOSED".to_string(),
                    reason,
                });
            }
            Some(pr) => {
                let reason = format!(
                    "Pull request #{} is not merged yet ({})",
                    pr.number, pr.state
                );
                if !quiet_stdout {
                    print_warning(format!(
                        "Skipping '{}' ('{}'): {}",
                        slot.name, slot.branch, reason
                    ));
                }
                skipped.push(PrSkippedItem {
                    name: slot.name,
                    branch: slot.branch,
                    state: pr.state.to_string(),
                    reason,
                });
            }
            None => {
                let reason = "No pull request found for branch".to_string();
                if !quiet_stdout {
                    print_warning(format!(
                        "Skipping '{}' ('{}'): {}",
                        slot.name, slot.branch, reason
                    ));
                }
                skipped.push(PrSkippedItem {
                    name: slot.name,
                    branch: slot.branch,
                    state: "NONE".to_string(),
                    reason,
                });
            }
        }
    }

    let main_pulled = if !synced.is_empty() {
        pull_main_branch_safely(&toplevel, &config, remote_opt.as_deref(), quiet_stdout)
    } else {
        false
    };

    Ok(PrSyncSummary {
        synced,
        skipped,
        main_pulled,
        primary_root: toplevel.to_string_lossy().to_string(),
    })
}

/// Syncs merged Pull Requests using the auto-detected or configured forge provider.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::workflow::pr::{pr_sync, PrSyncOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_sync(
///     PrSyncOptions {
///         all: true,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     true,
/// )?;
/// assert!(summary.synced.is_empty() || summary.synced[0].slot_id >= 1);
/// # Ok(())
/// # }
/// ```
pub fn pr_sync(
    options: PrSyncOptions<'_>,
    quiet_stdout: bool,
) -> Result<PrSyncSummary, WorkflowError> {
    let (toplevel, _, config) = load_repo_context(options.repo_root)?;
    let provider = resolve_provider_for_repo(&toplevel, &config, options.remote)?;
    pr_sync_with_provider(options, provider.as_ref(), quiet_stdout)
}

/// Merges a Pull Request on the forge via the injected `provider` and chains atomically into
/// worktree teardown, `post_finish` execution, and `main` fast-forward pull.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::{GhProvider, MergeStrategy};
/// use git_claw::workflow::pr::{pr_merge_with_provider, PrMergeOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_merge_with_provider(
///     PrMergeOptions {
///         name: Some("auth"),
///         strategy: MergeStrategy::Squash,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     &GhProvider,
///     true,
/// )?;
/// assert_eq!(summary.name, "auth");
/// # Ok(())
/// # }
/// ```
pub fn pr_merge_with_provider(
    options: PrMergeOptions<'_>,
    provider: &dyn PrProvider,
    quiet_stdout: bool,
) -> Result<PrMergeSummary, WorkflowError> {
    let (toplevel, common_dir, config) = load_repo_context(options.repo_root)?;
    let registry_path = common_dir.join("claw/slots.json");
    let registry = SlotRegistry::load_or_empty(&registry_path)?;

    let local_slot: Option<SlotRecord> =
        if let Some(num) = options.name.and_then(parse_pr_number_arg) {
            if let Some(slot) = registry.find_by_pr(num) {
                Some(slot.clone())
            } else {
                let pr = provider.get_pr_by_number(&toplevel, num)?;
                if let Some(slot) = registry.slots.iter().find(|s| s.branch == pr.branch) {
                    Some(slot.clone())
                } else {
                    if !matches!(pr.state, PrState::Open | PrState::Draft) {
                        return Err(WorkflowError::ExecutionFailed(format!(
                            "Pull request #{} is {} and cannot be merged",
                            pr.number, pr.state
                        )));
                    }
                    let merged = provider.merge_pr_by_number(
                        &toplevel,
                        num,
                        options.strategy,
                        !options.keep_remote,
                    )?;
                    let remote_opt = resolve_optional_remote(&toplevel, &config, options.remote);
                    let mut remote_deleted = false;
                    if !options.keep_remote && !merged.branch.is_empty() {
                        if let Some(ref remote) = remote_opt {
                            match git_remote_branch_exists(&toplevel, remote, &merged.branch) {
                                Ok(true) => {
                                    if let Err(e) =
                                        git_delete_remote_branch(&toplevel, remote, &merged.branch)
                                    {
                                        print_warning(format!(
                                            "Failed to delete remote branch '{}' from '{}': {}",
                                            merged.branch, remote, e
                                        ));
                                    } else {
                                        remote_deleted = true;
                                    }
                                }
                                Ok(false) => {
                                    remote_deleted = true;
                                }
                                Err(e) => {
                                    print_warning(format!(
                                        "Could not check remote branch '{}' on '{}': {}",
                                        merged.branch, remote, e
                                    ));
                                }
                            }
                        }
                    }
                    let main_pulled = pull_main_branch_safely(
                        &toplevel,
                        &config,
                        remote_opt.as_deref(),
                        quiet_stdout,
                    );
                    let target_branch = if merged.base.is_empty() {
                        config.main_branch().to_string()
                    } else {
                        merged.base
                    };
                    if !quiet_stdout {
                        print_success(format!(
                            "Merged PR #{} ('{}') on forge",
                            merged.number, merged.branch
                        ));
                    }
                    return Ok(PrMergeSummary {
                        number: merged.number,
                        url: merged.url,
                        name: format!("pr-{}", merged.number),
                        branch: merged.branch,
                        target_branch,
                        slot_id: None,
                        primary_root: toplevel.to_string_lossy().to_string(),
                        remote_deleted,
                        main_pulled,
                    });
                }
            }
        } else {
            Some(resolve_target_slot(&registry, options.name, options.repo_root)?.clone())
        };

    let slot = local_slot.expect("local slot resolved");
    if is_spike_slot(&slot) {
        return Err(WorkflowError::ExecutionFailed(format!(
            "Cannot merge spike worktree '{}' ('{}'); use `git claw spike drop {}` instead",
            slot.name, slot.branch, slot.name
        )));
    }

    let worktree_path = PathBuf::from(&slot.path);
    if !worktree_path.exists() || !git_branch_exists(&toplevel, &slot.branch)? {
        return Err(WorkflowError::WorktreeNotFound(slot.name));
    }

    // Enforce clean working tree guard BEFORE mutating remote PR state
    check_sync_safety_guards(&worktree_path, &slot, &config, None, options.force)?;

    let pr = match lookup_pr_for_slot(provider, &toplevel, &slot)? {
        Some(pr) if matches!(pr.state, PrState::Open | PrState::Draft) => pr,
        Some(pr) if pr.state == PrState::Merged => {
            return Err(WorkflowError::ExecutionFailed(format!(
                "Pull request #{} for '{}' is already merged; run `git claw pr sync` to clean up",
                pr.number, slot.branch
            )));
        }
        Some(pr) => {
            return Err(WorkflowError::ExecutionFailed(format!(
                "Pull request #{} for '{}' is {} and cannot be merged",
                pr.number, slot.branch, pr.state
            )));
        }
        None => {
            return Err(WorkflowError::ExecutionFailed(format!(
                "No pull request found for branch '{}'; run `git claw pr create` first",
                slot.branch
            )));
        }
    };

    // Guard against unpushed local commits before merging and deleting the branch
    let expected_sha = (!pr.head_sha.trim().is_empty()).then_some(pr.head_sha.as_str());
    check_sync_safety_guards(&worktree_path, &slot, &config, expected_sha, options.force)?;

    if let Some(num) = slot.pr_number {
        provider.merge_pr_by_number(&toplevel, num, options.strategy, !options.keep_remote)?;
    } else {
        provider.merge_pr(&MergePrRequest {
            repo_root: &toplevel,
            branch: &slot.branch,
            strategy: options.strategy,
            delete_remote: !options.keep_remote,
        })?;
    }

    let remote_opt = resolve_optional_remote(&toplevel, &config, options.remote);
    let remote_deleted = cleanup_merged_worktree(
        &toplevel,
        &common_dir,
        &config,
        &slot,
        remote_opt.as_deref(),
        options.keep_remote,
        options.force,
        None,
        quiet_stdout,
    )?;

    let main_pulled =
        pull_main_branch_safely(&toplevel, &config, remote_opt.as_deref(), quiet_stdout);

    if !quiet_stdout {
        print_success(format!(
            "Merged PR #{} for '{}' (Slot {}) and cleaned up worktree",
            pr.number, slot.name, slot.id
        ));
    }

    Ok(PrMergeSummary {
        number: pr.number,
        url: pr.url,
        name: slot.name,
        branch: slot.branch,
        target_branch: if pr.base.is_empty() {
            config.main_branch().to_string()
        } else {
            pr.base
        },
        slot_id: Some(slot.id),
        primary_root: toplevel.to_string_lossy().to_string(),
        remote_deleted,
        main_pulled,
    })
}

/// Merges a Pull Request using the auto-detected or configured forge provider and cleans up atomically.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::MergeStrategy;
/// use git_claw::workflow::pr::{pr_merge, PrMergeOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_merge(
///     PrMergeOptions {
///         name: Some("auth"),
///         strategy: MergeStrategy::Merge,
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     true,
/// )?;
/// assert_eq!(summary.target_branch, "main");
/// # Ok(())
/// # }
/// ```
pub fn pr_merge(
    options: PrMergeOptions<'_>,
    quiet_stdout: bool,
) -> Result<PrMergeSummary, WorkflowError> {
    let (toplevel, _, config) = load_repo_context(options.repo_root)?;
    let provider = resolve_provider_for_repo(&toplevel, &config, options.remote)?;
    pr_merge_with_provider(options, provider.as_ref(), quiet_stdout)
}

/// Lists repository Pull Requests / Merge Requests across all authors via the injected `provider`.
///
/// Works even when zero local worktrees exist.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::GhProvider;
/// use git_claw::workflow::pr::{pr_list_with_provider, PrListOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_list_with_provider(
///     PrListOptions {
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     &GhProvider,
///     true,
/// )?;
/// let _ = summary.pull_requests;
/// # Ok(())
/// # }
/// ```
pub fn pr_list_with_provider(
    options: PrListOptions<'_>,
    provider: &dyn PrProvider,
    quiet_stdout: bool,
) -> Result<PrListSummary, WorkflowError> {
    let (toplevel, _, _) = load_repo_context(options.repo_root)?;
    let filter = PrListFilter {
        state: options.state,
        limit: options.limit,
    };
    let prs = provider.list_prs(&toplevel, &filter)?;
    let pull_requests: Vec<PrListItem> = prs
        .into_iter()
        .map(|st| PrListItem {
            number: st.number,
            title: st.title,
            author: st.author,
            branch: st.branch,
            base: st.base,
            state: st.state.to_string(),
            review_decision: st.review_decision.to_string(),
            checks_state: st.checks_state.to_string(),
            url: st.url,
        })
        .collect();

    if !quiet_stdout {
        print_pr_list_table(&pull_requests);
    }

    Ok(PrListSummary { pull_requests })
}

/// Lists repository Pull Requests / Merge Requests using the auto-detected or configured forge provider.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::workflow::pr::{pr_list, PrListOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_list(
///     PrListOptions {
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     true,
/// )?;
/// let _ = summary.pull_requests;
/// # Ok(())
/// # }
/// ```
pub fn pr_list(
    options: PrListOptions<'_>,
    quiet_stdout: bool,
) -> Result<PrListSummary, WorkflowError> {
    let (toplevel, _, config) = load_repo_context(options.repo_root)?;
    let provider = resolve_provider_for_repo(&toplevel, &config, options.remote)?;
    pr_list_with_provider(options, provider.as_ref(), quiet_stdout)
}

fn fetch_pr_branch_ref(
    toplevel: &Path,
    remote: &str,
    forge_hint: Option<ForgeKind>,
    pr_number: u64,
    pr_branch: &str,
    local_branch: &str,
) -> Result<(), WorkflowError> {
    let mut refspecs: Vec<String> = match forge_hint {
        Some(ForgeKind::GitLab) => vec![format!(
            "+refs/merge-requests/{}/head:refs/heads/{}",
            pr_number, local_branch
        )],
        Some(ForgeKind::GitHub) => vec![format!(
            "+refs/pull/{}/head:refs/heads/{}",
            pr_number, local_branch
        )],
        None => vec![
            format!("+refs/pull/{}/head:refs/heads/{}", pr_number, local_branch),
            format!(
                "+refs/merge-requests/{}/head:refs/heads/{}",
                pr_number, local_branch
            ),
        ],
    };

    if !pr_branch.is_empty() {
        refspecs.push(format!(
            "+refs/heads/{}:refs/heads/{}",
            pr_branch, local_branch
        ));
    }

    let mut last_err = None;
    for refspec in &refspecs {
        match git_fetch_refspec(toplevel, remote, refspec) {
            Ok(()) => return Ok(()),
            Err(e) => last_err = Some(e),
        }
    }

    Err(WorkflowError::Git(last_err.expect("at least one refspec")))
}

/// Checks out Pull Request / Merge Request `options.number` into a fully isolated review worktree
/// via the injected `provider`.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::GhProvider;
/// use git_claw::workflow::pr::{pr_checkout_with_provider, PrCheckoutOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_checkout_with_provider(
///     PrCheckoutOptions {
///         number: 21,
///         name: None,
///         isolated: false,
///         remote: None,
///         repo_root: Some(Path::new(".")),
///     },
///     &GhProvider,
///     true,
/// )?;
/// assert_eq!(summary.number, 21);
/// # Ok(())
/// # }
/// ```
pub fn pr_checkout_with_provider(
    options: PrCheckoutOptions<'_>,
    provider: &dyn PrProvider,
    quiet_stdout: bool,
) -> Result<PrCheckoutSummary, WorkflowError> {
    let (toplevel, common_dir, config) = load_repo_context(options.repo_root)?;
    let repo_name = resolve_repo_name(&toplevel);
    let remote = resolve_remote_name(&toplevel, &config, options.remote)?;
    let forge_hint = git_remote_url(&toplevel, &remote)
        .ok()
        .and_then(|url| detect_forge_kind(&url, config.pr_provider()).ok());

    let pr = provider.get_pr_by_number(&toplevel, options.number)?;

    let leaf_name = options
        .name
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("pr-{}", pr.number));
    validate_leaf_name(&leaf_name)?;

    let raw_worktree_root = config.worktree_root(&repo_name);
    let worktree_root = if Path::new(&raw_worktree_root).is_absolute() {
        PathBuf::from(raw_worktree_root)
    } else {
        toplevel.join(raw_worktree_root)
    };
    let worktree_path = worktree_root.join(&leaf_name);

    let lock_path = common_dir.join("claw/slots.lock");
    let registry_path = common_dir.join("claw/slots.json");
    let _lock = SlotLock::acquire(&lock_path)?;

    let mut registry = SlotRegistry::load_or_empty(&registry_path)?;
    let _ = registry.auto_gc(&registry_path, Some(&toplevel), true);

    if let Some(existing) = registry.find_by_pr(pr.number) {
        return Err(WorkflowError::ExecutionFailed(format!(
            "PR #{} is already checked out in worktree '{}' (Slot {}); run `git claw cd {}` to enter it",
            pr.number, existing.name, existing.id, existing.name
        )));
    }
    if !pr.branch.is_empty() {
        if let Some(existing) = registry.slots.iter().find(|s| s.branch == pr.branch) {
            return Err(WorkflowError::ExecutionFailed(format!(
                "Branch '{}' for PR #{} is already active in worktree '{}' (Slot {}); run `git claw cd {}` to enter it",
                pr.branch, pr.number, existing.name, existing.id, existing.name
            )));
        }
    }
    if registry.find_by_name(&leaf_name).is_some() {
        return Err(WorkflowError::DuplicateSlotName(leaf_name));
    }

    let primary_current_branch = git_current_branch(&toplevel).ok().flatten();
    let local_branch = if !pr.branch.is_empty()
        && pr.branch != config.main_branch()
        && primary_current_branch.as_deref() != Some(pr.branch.as_str())
        && !registry.slots.iter().any(|s| s.branch == pr.branch)
    {
        pr.branch.clone()
    } else {
        format!("pr/{}", pr.number)
    };

    fetch_pr_branch_ref(
        &toplevel,
        &remote,
        forge_hint,
        pr.number,
        &pr.branch,
        &local_branch,
    )?;

    let slot_id = allocate_lowest_slot(registry.occupied_ids());
    create_worktree_from_existing_branch(&toplevel, &worktree_path, &local_branch)?;

    let (effective_ports, test_database) = initialize_worktree_environment(
        &toplevel,
        &worktree_path,
        &repo_name,
        &leaf_name,
        slot_id,
        options.isolated,
        &config,
    )?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    registry.slots.push(SlotRecord {
        id: slot_id,
        name: leaf_name.clone(),
        branch_type: "pr".to_string(),
        branch: local_branch.clone(),
        path: worktree_path.to_string_lossy().to_string(),
        allocated_at: now.to_string(),
        issue_number: None,
        issue_title: None,
        pr_number: Some(pr.number),
    });
    registry.save_atomic(&registry_path)?;
    drop(_lock);

    run_post_start_side_effects(
        &toplevel,
        &worktree_path,
        &leaf_name,
        &local_branch,
        slot_id,
        &effective_ports,
        &config,
        quiet_stdout,
    );

    if !quiet_stdout {
        print_success(format!(
            "Checked out PR #{} into worktree '{}' (Slot: {}, Branch: {}, Path: {})",
            pr.number,
            leaf_name,
            slot_id,
            local_branch,
            worktree_path.display()
        ));
    }

    Ok(PrCheckoutSummary {
        number: pr.number,
        title: pr.title,
        author: pr.author,
        url: pr.url,
        slot_id,
        name: leaf_name,
        branch: local_branch,
        path: worktree_path.to_string_lossy().to_string(),
        ports: effective_ports,
        test_database,
    })
}

/// Checks out Pull Request / Merge Request `options.number` into an isolated review worktree
/// using the auto-detected or configured forge provider.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::workflow::pr::{pr_checkout, PrCheckoutOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_checkout(
///     PrCheckoutOptions {
///         number: 21,
///         name: None,
///         isolated: false,
///         remote: None,
///         repo_root: Some(Path::new(".")),
///     },
///     true,
/// )?;
/// assert_eq!(summary.number, 21);
/// # Ok(())
/// # }
/// ```
pub fn pr_checkout(
    options: PrCheckoutOptions<'_>,
    quiet_stdout: bool,
) -> Result<PrCheckoutSummary, WorkflowError> {
    let (toplevel, _, config) = load_repo_context(options.repo_root)?;
    let provider = resolve_provider_for_repo(&toplevel, &config, options.remote)?;
    pr_checkout_with_provider(options, provider.as_ref(), quiet_stdout)
}

/// Approves a Pull Request / Merge Request by number or from an active worktree via `provider`.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::pr::GhProvider;
/// use git_claw::workflow::pr::{pr_approve_with_provider, PrApproveOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_approve_with_provider(
///     PrApproveOptions {
///         name: Some("21"),
///         comment: Some("LGTM"),
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     &GhProvider,
///     true,
/// )?;
/// assert!(summary.approved);
/// # Ok(())
/// # }
/// ```
pub fn pr_approve_with_provider(
    options: PrApproveOptions<'_>,
    provider: &dyn PrProvider,
    quiet_stdout: bool,
) -> Result<PrApproveSummary, WorkflowError> {
    let (toplevel, common_dir, _) = load_repo_context(options.repo_root)?;

    let pr = if let Some(num) = options.name.and_then(parse_pr_number_arg) {
        provider.get_pr_by_number(&toplevel, num)?
    } else {
        let registry_path = common_dir.join("claw/slots.json");
        let registry = SlotRegistry::load_or_empty(&registry_path)?;
        let slot = resolve_target_slot(&registry, options.name, options.repo_root)?;
        match lookup_pr_for_slot(provider, &toplevel, slot)? {
            Some(pr) => pr,
            None => {
                return Err(WorkflowError::ExecutionFailed(format!(
                    "No pull request found for branch '{}'",
                    slot.branch
                )));
            }
        }
    };

    provider.approve_pr(&toplevel, pr.number, options.comment)?;

    if !quiet_stdout {
        print_success(format!("Approved PR #{} ({})", pr.number, pr.url));
    }

    Ok(PrApproveSummary {
        number: pr.number,
        url: pr.url,
        branch: pr.branch,
        approved: true,
    })
}

/// Approves a Pull Request / Merge Request using the auto-detected or configured forge provider.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::workflow::pr::{pr_approve, PrApproveOptions};
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let summary = pr_approve(
///     PrApproveOptions {
///         name: Some("21"),
///         repo_root: Some(Path::new(".")),
///         ..Default::default()
///     },
///     true,
/// )?;
/// assert!(summary.approved);
/// # Ok(())
/// # }
/// ```
pub fn pr_approve(
    options: PrApproveOptions<'_>,
    quiet_stdout: bool,
) -> Result<PrApproveSummary, WorkflowError> {
    let (toplevel, _, config) = load_repo_context(options.repo_root)?;
    let provider = resolve_provider_for_repo(&toplevel, &config, options.remote)?;
    pr_approve_with_provider(options, provider.as_ref(), quiet_stdout)
}
