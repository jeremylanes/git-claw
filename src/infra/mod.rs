//! Infrastructure Layer (side-effects, external process execution, filesystem I/O).

pub mod docker;
pub mod env_file;
pub mod error;
pub mod fs;
pub mod git;
pub mod herdr;
pub mod hook;
pub mod lock;
pub mod pr;
pub mod registry;
pub mod runtime;
pub mod worktree;

pub use docker::generate_docker_compose_override;
pub use env_file::{sanitize_compose_project_name, write_env_worktree};
pub use error::{GitError, HookError, LockError, PrError, RegistryError, WorktreeError};
pub use fs::link_shared_cache_directories;
pub use git::{
    git_checkout, git_commit_files, git_current_branch, git_delete_branch_force, git_fetch_refspec,
    git_head_oid, git_is_clean, git_is_worktree_dirty, git_merge, git_pull_ff_only, git_remote_url,
    git_worktree_prune, resolve_git_common_dir, resolve_primary_repo_root, resolve_repo_name,
    resolve_toplevel,
};
pub use herdr::{is_herdr_active, open_worktree_in_herdr};
pub use hook::{
    execute_hook_command, run_post_finish_hook, run_post_start_hook, run_pre_finish_hook,
    run_pre_pr_hook, run_pre_pr_hook_with_output,
};
pub use lock::SlotLock;
pub use pr::{
    detect_forge_kind, issue_provider_for_forge, parse_gh_issue_json, parse_gh_issue_list_json,
    parse_gh_pr_list_all_json, parse_gh_pr_list_json, parse_gh_pr_view_json, parse_glab_issue_json,
    parse_glab_issue_list_json, parse_glab_mr_list_all_json, parse_glab_mr_list_json,
    parse_glab_mr_view_json, provider_for_forge, ChecksState, CreatePrRequest, ForgeKind,
    GhProvider, GlabProvider, IssueInfo, IssueListFilter, IssueProvider, MergePrRequest,
    MergeStrategy, MergeableState, PrInfo, PrListFilter, PrProvider, PrState, PrStatus,
    ReviewDecision,
};
pub use registry::{SlotRecord, SlotRegistry};
pub use runtime::{ensure_python_runtime_shim, resolve_runtime_python_dir};
pub use worktree::{
    create_worktree, create_worktree_from_existing_branch, delete_branch, remove_worktree,
};
