//! Application Layer (workflow orchestration and command handlers).

pub mod changelog;
pub mod completion;
pub mod error;
pub mod finish;
pub mod init;
pub mod issue;
pub mod list;
pub mod nav;
pub mod pr;
pub mod publish;
pub mod run;
pub mod shell;
pub mod spike;
pub mod start;
pub mod tag;

pub use changelog::{current_date_ymd, generate_changelog_entry, update_changelog_file};
pub use completion::{generate_completion, run_completion_workflow};
pub use error::WorkflowError;
pub use finish::{finish_worktree, finish_worktree_summary, FinishOptions};
pub use init::{
    run_init_workflow, run_init_workflow_summary, run_init_workflow_with_io, scan_environment,
    InitOptions,
};
pub use issue::{
    issue_list, issue_list_with_provider, issue_start, issue_start_with_provider, issue_view,
    issue_view_with_provider, IssueListOptions, IssueStartOptions, IssueViewOptions,
};
pub use list::{list_worktrees, list_worktrees_summary, list_worktrees_with_output};
pub use nav::{cd_worktree, open_worktree, CdOptions, OpenOptions};
pub use pr::{
    ensure_issue_closing_reference, parse_pr_number_arg, pr_approve, pr_approve_with_provider,
    pr_checkout, pr_checkout_with_provider, pr_create, pr_create_with_provider, pr_list,
    pr_list_with_provider, pr_merge, pr_merge_with_provider, pr_open, pr_open_with_provider,
    pr_status, pr_status_with_provider, pr_sync, pr_sync_with_provider, PrApproveOptions,
    PrCheckoutOptions, PrCreateOptions, PrListOptions, PrMergeOptions, PrOpenOptions,
    PrStatusOptions, PrSyncOptions,
};
pub use publish::{
    publish_worktree, publish_worktree_summary, resolve_active_worktree_slot, PublishOptions,
};
pub use run::{run_command, RunOptions};
pub use shell::{
    generate_fish_hook, generate_posix_hook, generate_shell_hook, run_shell_hook, ShellHookOptions,
};
pub use spike::{drop_spike, drop_spike_summary, DropSpikeOptions};
pub use start::{
    propagate_environment_files, start_worktree, start_worktree_summary, StartOptions,
};
pub use tag::{
    tag_release, update_cargo_toml_version, update_pyproject_toml_version, update_toml_version,
    TagOptions,
};
