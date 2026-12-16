//! Clap CLI argument definitions and Git subcommand normalization.

use clap::{Parser, Subcommand};
use std::ffi::OsString;

/// Deterministic git worktree orchestration engine for developers and AI agents.
///
/// # Examples
///
/// ```
/// use git_claw::cli::{Cli, Commands};
///
/// let cli = Cli::try_parse_from_args(["git-claw", "list", "--json"]).unwrap();
/// assert!(matches!(cli.command, Some(Commands::List { json: true })));
/// ```
#[derive(Parser, Debug, Clone, PartialEq, Eq)]
#[command(
    name = "git-claw",
    bin_name = "git-claw",
    version,
    about = "Deterministic git worktree orchestration engine for developers and AI agents",
    long_about = None
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

/// Top-level `git-claw` CLI subcommands.
///
/// # Examples
///
/// ```
/// use git_claw::cli::{Cli, Commands};
///
/// let cli = Cli::try_parse_from_args(["git-claw", "finish", "auth", "--json"]).unwrap();
/// assert!(matches!(cli.command, Some(Commands::Finish { json: true, .. })));
/// ```
#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum Commands {
    /// Manage feature worktrees
    Feature {
        #[command(subcommand)]
        action: WorktreeAction,
    },
    /// Manage bugfix worktrees
    Bugfix {
        #[command(subcommand)]
        action: WorktreeAction,
    },
    /// Manage hotfix worktrees
    Hotfix {
        #[command(subcommand)]
        action: WorktreeAction,
    },
    /// Manage spike worktrees
    Spike {
        #[command(subcommand)]
        action: SpikeAction,
    },
    /// Complete a worktree, run tests, merge into main, and clean up
    Finish {
        /// Worktree name (inferred from cwd if omitted)
        name: Option<String>,
        /// Force completion even if pre-finish hooks fail
        #[arg(long)]
        force: bool,
        /// Keep remote branch on remote repository instead of deleting it
        #[arg(long, short = 'k')]
        keep_remote: bool,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Publish a worktree branch to remote with upstream tracking
    Publish {
        /// Worktree name (inferred from cwd if omitted)
        name: Option<String>,
        /// Remote repository name (defaults to origin)
        #[arg(long)]
        remote: Option<String>,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Manage Pull Requests / Merge Requests for active worktrees
    #[command(alias = "pull-request", alias = "mr", long_about = None)]
    Pr {
        #[command(subcommand)]
        action: PrAction,
    },
    /// Inspect forge issues and start issue-linked worktrees
    #[command(alias = "issues", long_about = None)]
    Issue {
        #[command(subcommand)]
        action: IssueAction,
    },
    /// List all active worktree slots
    List {
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Run an arbitrary command inside a worktree with environment injected
    Run {
        /// Worktree name (inferred from cwd if omitted)
        name: Option<String>,
        /// Shell command to execute
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Open the worktree in configured editor ($EDITOR or code/cursor)
    Open {
        /// Worktree name (inferred from cwd if omitted)
        name: Option<String>,
    },
    /// Print the worktree path (usable with cd $(git claw cd <name>))
    Cd {
        /// Worktree name (inferred from cwd if omitted)
        name: Option<String>,
    },
    /// Create an annotated SemVer release tag on main (auto-infers version and changelog from Conventional Commits if omitted)
    Tag {
        /// SemVer version tag (e.g., v1.2.0; if omitted, automatically inferred from Conventional Commits)
        version: Option<String>,
    },
    /// Initialize git-claw configuration for the current repository
    Init {
        /// Automatically accept all inferred defaults without prompting
        #[arg(long, short = 'y')]
        yes: bool,
        /// Output structured JSON summary to stdout (requires --yes)
        #[arg(long)]
        json: bool,
    },
    /// Output shell integration script for auto-cd navigation
    #[command(name = "shell-hook")]
    ShellHook {
        /// Target shell (bash, zsh, fish)
        #[arg(default_value = "bash")]
        shell: String,
    },
    /// Generate shell auto-completion script
    #[command(alias = "completions")]
    Completion {
        /// Target shell
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
}

/// Subcommands for `feature`, `bugfix`, and `hotfix` worktree lifecycles.
///
/// # Examples
///
/// ```
/// use git_claw::cli::{Cli, Commands, WorktreeAction};
///
/// let cli = Cli::try_parse_from_args(["git-claw", "feature", "start", "demo", "--json"]).unwrap();
/// match cli.command {
///     Some(Commands::Feature { action: WorktreeAction::Start { name, json, .. } }) => {
///         assert_eq!(name, "demo");
///         assert!(json);
///     }
///     _ => panic!("unexpected parse result"),
/// }
/// ```
#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum WorktreeAction {
    /// Create and start a new worktree
    Start {
        /// Name of the branch/worktree (kebab-case)
        name: String,
        /// Skip shared cache directory symlinking
        #[arg(long)]
        isolated: bool,
        /// Automatically navigate (cd) to the worktree directory after creation
        #[arg(long)]
        cd: bool,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Publish the worktree branch to remote with upstream tracking
    Publish {
        /// Worktree name (inferred from cwd if omitted)
        name: Option<String>,
        /// Remote repository name (defaults to origin)
        #[arg(long)]
        remote: Option<String>,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
}

/// Subcommands for `spike` disposable worktrees.
///
/// # Examples
///
/// ```
/// use git_claw::cli::{Cli, Commands, SpikeAction};
///
/// let cli = Cli::try_parse_from_args(["git-claw", "spike", "drop", "poc", "--json"]).unwrap();
/// assert!(matches!(
///     cli.command,
///     Some(Commands::Spike { action: SpikeAction::Drop { json: true, .. } })
/// ));
/// ```
#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum SpikeAction {
    /// Create and start a new spike worktree
    Start {
        /// Name of the spike branch/worktree (kebab-case)
        name: String,
        /// Skip shared cache directory symlinking
        #[arg(long)]
        isolated: bool,
        /// Automatically navigate (cd) to the worktree directory after creation
        #[arg(long)]
        cd: bool,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Drop a spike worktree without merging
    Drop {
        /// Name of the spike branch/worktree
        name: String,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
}

/// Subcommands for Pull Request / Merge Request orchestration (`git claw pr`).
///
/// # Examples
///
/// ```
/// use git_claw::cli::{Cli, Commands, PrAction};
///
/// let cli = Cli::try_parse_from_args(["git-claw", "pr", "status", "--all", "--json"]).unwrap();
/// assert!(matches!(
///     cli.command,
///     Some(Commands::Pr { action: PrAction::Status { all: true, json: true, .. } })
/// ));
/// ```
#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum PrAction {
    /// Push branch and create (or reuse) a Pull Request / Merge Request
    #[command(long_about = None)]
    Create {
        /// Worktree name (inferred from cwd if omitted)
        name: Option<String>,
        /// Pull Request title
        #[arg(long, short = 't')]
        title: Option<String>,
        /// Pull Request body/description
        #[arg(long, short = 'b')]
        body: Option<String>,
        /// Create Pull Request as a draft
        #[arg(long)]
        draft: bool,
        /// Target base branch (defaults to configured main_branch)
        #[arg(long)]
        base: Option<String>,
        /// Remote repository name (defaults to configured remote or origin)
        #[arg(long)]
        remote: Option<String>,
        /// Open the Pull Request in the browser after creation
        #[arg(long)]
        web: bool,
        /// Force PR creation even if pre_pr hook fails
        #[arg(long)]
        force: bool,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Inspect Pull Request / Merge Request status (read-only)
    #[command(long_about = None)]
    Status {
        /// Worktree name (inferred from cwd or shows all if run from primary root)
        name: Option<String>,
        /// Show Pull Request status for all active non-spike worktrees
        #[arg(long, short = 'a')]
        all: bool,
        /// Remote repository name (defaults to configured remote or origin)
        #[arg(long)]
        remote: Option<String>,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Sync merged Pull Requests, remove finished worktrees, and pull main
    #[command(long_about = None)]
    Sync {
        /// Worktree name (inferred from cwd or syncs all if run from primary root)
        name: Option<String>,
        /// Sync all active non-spike worktrees
        #[arg(long, short = 'a')]
        all: bool,
        /// Remote repository name (defaults to configured remote or origin)
        #[arg(long)]
        remote: Option<String>,
        /// Keep remote branch instead of deleting it after sync
        #[arg(long, short = 'k')]
        keep_remote: bool,
        /// Bypass dirty worktree and post-merge commit safety guards
        #[arg(long)]
        force: bool,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Merge a Pull Request on the forge and clean up its worktree atomically
    #[command(long_about = None)]
    Merge {
        /// Worktree name or PR/MR number (inferred from cwd if omitted)
        name: Option<String>,
        /// Squash commits when merging
        #[arg(long, conflicts_with_all = ["rebase", "merge"])]
        squash: bool,
        /// Rebase commits when merging
        #[arg(long, conflicts_with_all = ["squash", "merge"])]
        rebase: bool,
        /// Create a merge commit when merging
        #[arg(long, conflicts_with_all = ["squash", "rebase"])]
        merge: bool,
        /// Remote repository name (defaults to configured remote or origin)
        #[arg(long)]
        remote: Option<String>,
        /// Keep remote branch instead of deleting it after merge
        #[arg(long, short = 'k')]
        keep_remote: bool,
        /// Bypass dirty worktree safety guard before merging
        #[arg(long)]
        force: bool,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Open the Pull Request / Merge Request in the browser
    #[command(long_about = None)]
    Open {
        /// Worktree name or PR/MR number (inferred from cwd if omitted)
        name: Option<String>,
        /// Remote repository name (defaults to configured remote or origin)
        #[arg(long)]
        remote: Option<String>,
    },
    /// List repository Pull Requests / Merge Requests across all authors (read-only)
    #[command(long_about = None)]
    List {
        /// Filter by PR/MR state (open, closed, merged, all)
        #[arg(long, default_value = "open", value_parser = ["open", "closed", "merged", "all"])]
        state: String,
        /// Maximum number of PRs/MRs to return
        #[arg(long, default_value_t = 30)]
        limit: u32,
        /// Remote repository name (defaults to configured remote or origin)
        #[arg(long)]
        remote: Option<String>,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Fetch a Pull Request / Merge Request into a fully isolated review worktree
    #[command(long_about = None)]
    Checkout {
        /// Pull Request / Merge Request number
        number: u64,
        /// Custom worktree leaf name (defaults to pr-<number>)
        #[arg(long)]
        name: Option<String>,
        /// Skip shared cache directory symlinking
        #[arg(long)]
        isolated: bool,
        /// Automatically navigate (cd) to the review worktree after checkout
        #[arg(long)]
        cd: bool,
        /// Remote repository name (defaults to configured remote or origin)
        #[arg(long)]
        remote: Option<String>,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Approve a Pull Request / Merge Request by number or from an active worktree
    #[command(long_about = None)]
    Approve {
        /// PR/MR number (e.g., 21 or #21) or worktree name (inferred from cwd if omitted)
        name: Option<String>,
        /// Optional approval review comment
        #[arg(long, short = 'c')]
        comment: Option<String>,
        /// Remote repository name (defaults to configured remote or origin)
        #[arg(long)]
        remote: Option<String>,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
}

/// Subcommands for forge issue orchestration (`git claw issue`).
///
/// # Examples
///
/// ```
/// use git_claw::cli::{Cli, Commands, IssueAction};
///
/// let cli = Cli::try_parse_from_args(["git-claw", "issue", "start", "42", "--cd"]).unwrap();
/// assert!(matches!(
///     cli.command,
///     Some(Commands::Issue { action: IssueAction::Start { number: 42, cd: true, .. } })
/// ));
/// ```
#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum IssueAction {
    /// List open issues from the configured forge (read-only)
    #[command(long_about = None)]
    List {
        /// Show only issues assigned to the current user
        #[arg(long)]
        mine: bool,
        /// Filter issues by label
        #[arg(long, short = 'l')]
        label: Option<String>,
        /// Maximum number of issues to return
        #[arg(long, default_value_t = 30)]
        limit: u32,
        /// Remote repository name (defaults to configured remote or origin)
        #[arg(long)]
        remote: Option<String>,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// View details of a single forge issue (or open in browser)
    #[command(long_about = None)]
    View {
        /// Forge issue number
        number: u64,
        /// Remote repository name (defaults to configured remote or origin)
        #[arg(long)]
        remote: Option<String>,
        /// Open the issue in the browser
        #[arg(long)]
        web: bool,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Start an isolated worktree linked to a forge issue
    #[command(long_about = None)]
    Start {
        /// Forge issue number
        number: u64,
        /// Override inferred branch type (feature, bugfix, hotfix)
        #[arg(long = "type", short = 't', value_parser = ["feature", "bugfix", "hotfix"])]
        branch_type: Option<String>,
        /// Override derived kebab-case worktree slug
        #[arg(long)]
        name: Option<String>,
        /// Skip shared cache directory symlinking
        #[arg(long)]
        isolated: bool,
        /// Automatically navigate (cd) to the worktree directory after creation
        #[arg(long)]
        cd: bool,
        /// Start a worktree even if the issue is already closed
        #[arg(long)]
        force: bool,
        /// Remote repository name (defaults to configured remote or origin)
        #[arg(long)]
        remote: Option<String>,
        /// Output structured JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
}

/// Normalizes CLI arguments to transparently support both direct `git-claw`
/// and git subcommand `git claw` (or `git-claw claw`) execution.
pub fn sanitize_args<I, T>(args: I) -> Vec<T>
where
    I: IntoIterator<Item = T>,
    T: AsRef<std::ffi::OsStr> + Clone,
{
    let mut vec: Vec<T> = args.into_iter().collect();
    if vec.len() > 1 && vec[1].as_ref() == "claw" {
        vec.remove(1);
    }
    vec
}

impl Cli {
    /// Parse arguments from process environment after normalizing leading 'claw' subcommand.
    pub fn parse_from_env() -> Self {
        let args = sanitize_args(std::env::args_os());
        Self::parse_from(args)
    }

    /// Try parsing arguments from an iterator of OsString.
    #[allow(dead_code)]
    pub fn try_parse_from_args<I, T>(args: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        let raw: Vec<OsString> = args.into_iter().map(Into::into).collect();
        let sanitized = sanitize_args(raw);
        Self::try_parse_from(sanitized)
    }
}
