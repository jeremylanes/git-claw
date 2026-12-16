//! Git CLI command wrappers for repository discovery, merge, and path resolution.

use crate::infra::error::GitError;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Resolves the Git common directory (`git rev-parse --git-common-dir`)
/// for repository-wide state like `claw/slots.json` and `claw/slots.lock`.
pub fn resolve_git_common_dir(repo_root: Option<&Path>) -> Result<PathBuf, GitError> {
    let mut cmd = Command::new("git");
    if let Some(root) = repo_root {
        cmd.current_dir(root);
    }
    cmd.args(["rev-parse", "--git-common-dir"]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not a git repository") {
            return Err(GitError::NotAGitRepository);
        }
        return Err(GitError::CommandFailed {
            command: "git rev-parse --git-common-dir".to_string(),
            message: stderr.trim().to_string(),
        });
    }

    let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let path = PathBuf::from(path_str);
    let resolved = if path.is_absolute() {
        path
    } else {
        let base = repo_root
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        base.join(path)
    };

    Ok(resolved.canonicalize().unwrap_or(resolved))
}

/// Resolves the top-level repository working tree directory (`git rev-parse --show-toplevel`).
pub fn resolve_toplevel(repo_root: Option<&Path>) -> Result<PathBuf, GitError> {
    let mut cmd = Command::new("git");
    if let Some(root) = repo_root {
        cmd.current_dir(root);
    }
    cmd.args(["rev-parse", "--show-toplevel"]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not a git repository") {
            return Err(GitError::NotAGitRepository);
        }
        return Err(GitError::CommandFailed {
            command: "git rev-parse --show-toplevel".to_string(),
            message: stderr.trim().to_string(),
        });
    }

    let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let path = PathBuf::from(path_str);
    Ok(path.canonicalize().unwrap_or(path))
}

/// Resolves the primary repository root directory even when invoked from inside a linked worktree.
///
/// In standard Git repositories and linked worktrees, `git rev-parse --git-common-dir` points
/// to `<primary_root>/.git`. If the common directory ends in `.git`, its parent directory is
/// returned as the primary repository root. Otherwise, it falls back cleanly to `resolve_toplevel(repo_root)`.
///
/// # Parameters
///
/// * `repo_root` - Optional path to run Git resolution from.
///
/// # Returns
///
/// Returns `Ok(PathBuf)` containing the canonical path to the primary repository root,
/// or `Err(GitError)` if resolution fails or the path is not a Git repository.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::resolve_primary_repo_root;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// let root = resolve_primary_repo_root(Some(Path::new(".")))?;
/// println!("Primary repository root: {:?}", root);
/// # Ok(())
/// # }
/// ```
pub fn resolve_primary_repo_root(repo_root: Option<&Path>) -> Result<PathBuf, GitError> {
    let common_dir = resolve_git_common_dir(repo_root)?;
    if common_dir.file_name().map(|n| n == ".git").unwrap_or(false) {
        if let Some(parent) = common_dir.parent() {
            return Ok(parent.to_path_buf());
        }
    }
    resolve_toplevel(repo_root)
}

/// Extracts repository name from top-level directory.
pub fn resolve_repo_name(toplevel: &Path) -> String {
    toplevel
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo")
        .to_string()
}

/// Runs `git worktree prune` to clean internal Git worktree tracking.
pub fn git_worktree_prune(repo_root: Option<&Path>) -> Result<(), GitError> {
    let mut cmd = Command::new("git");
    if let Some(root) = repo_root {
        cmd.current_dir(root);
    }
    cmd.args(["worktree", "prune"]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: "git worktree prune".to_string(),
            message: stderr.trim().to_string(),
        });
    }
    Ok(())
}

/// Checks whether the Git repository working tree has any unstaged or staged modifications.
pub fn git_is_clean(repo_root: &Path) -> Result<bool, GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    cmd.args(["status", "--porcelain"]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: "git status --porcelain".to_string(),
            message: stderr.trim().to_string(),
        });
    }

    Ok(output.stdout.is_empty())
}

/// Merges `branch` into the currently checked-out branch.
pub fn git_merge(repo_root: &Path, branch: &str) -> Result<(), GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    cmd.args(["merge", branch]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git merge {}", branch),
            message: stderr.trim().to_string(),
        });
    }

    Ok(())
}

/// Switches to the specified branch.
pub fn git_checkout(repo_root: &Path, branch: &str) -> Result<(), GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    cmd.args(["checkout", branch]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git checkout {}", branch),
            message: stderr.trim().to_string(),
        });
    }

    Ok(())
}

/// Resolves the abbreviated HEAD commit hash for a worktree.
pub fn git_head_commit(worktree_path: &Path) -> Result<String, GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(worktree_path);
    cmd.args(["rev-parse", "--short", "HEAD"]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: "git rev-parse --short HEAD".to_string(),
            message: stderr.trim().to_string(),
        });
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Creates an annotated Git tag on `target_ref`.
pub fn git_create_annotated_tag(
    repo_root: &Path,
    tag: &str,
    target_ref: &str,
    message: &str,
) -> Result<(), GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    cmd.args(["tag", "-a", tag, target_ref, "-m", message]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git tag -a {} {} -m {}", tag, target_ref, message),
            message: stderr.trim().to_string(),
        });
    }

    Ok(())
}

/// Checks if a branch exists locally in the repository.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_branch_exists;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// let exists = git_branch_exists(Path::new("."), "main")?;
/// assert!(exists);
/// # Ok(())
/// # }
/// ```
pub fn git_branch_exists(repo_root: &Path, branch: &str) -> Result<bool, GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    let ref_spec = if branch.starts_with("refs/heads/") {
        branch.to_string()
    } else {
        format!("refs/heads/{}", branch)
    };
    cmd.args(["rev-parse", "--verify", &ref_spec]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    Ok(output.status.success())
}

/// Returns the list of configured Git remotes in the repository.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_get_remotes;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// let remotes = git_get_remotes(Path::new("."))?;
/// assert!(remotes.contains(&"origin".to_string()));
/// # Ok(())
/// # }
/// ```
pub fn git_get_remotes(repo_root: &Path) -> Result<Vec<String>, GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    cmd.arg("remote");

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: "git remote".to_string(),
            message: stderr.trim().to_string(),
        });
    }

    let remotes = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    Ok(remotes)
}

/// Pushes the branch to the specified remote repository and configures upstream tracking.
///
/// Executes `git push -u <remote> <branch>`.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_push_upstream;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// git_push_upstream(Path::new("."), "origin", "feature/login")?;
/// # Ok(())
/// # }
/// ```
pub fn git_push_upstream(repo_root: &Path, remote: &str, branch: &str) -> Result<(), GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    cmd.args(["push", "-u", remote, branch]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git push -u {} {}", remote, branch),
            message: stderr.trim().to_string(),
        });
    }

    Ok(())
}

/// Checks whether a branch exists on the specified remote repository.
///
/// Executes `git ls-remote --heads <remote> <branch>`.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_remote_branch_exists;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// let exists = git_remote_branch_exists(Path::new("."), "origin", "feature/login")?;
/// assert!(exists);
/// # Ok(())
/// # }
/// ```
pub fn git_remote_branch_exists(
    repo_root: &Path,
    remote: &str,
    branch: &str,
) -> Result<bool, GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    cmd.args(["ls-remote", "--heads", remote, branch]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git ls-remote --heads {} {}", remote, branch),
            message: stderr.trim().to_string(),
        });
    }

    let expected_ref = if branch.starts_with("refs/heads/") {
        branch.to_string()
    } else {
        format!("refs/heads/{}", branch)
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let exists = stdout
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some(&expected_ref));

    Ok(exists)
}

/// Deletes a branch from the specified remote repository.
///
/// Executes `git push <remote> --delete <branch>`.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_delete_remote_branch;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// git_delete_remote_branch(Path::new("."), "origin", "feature/login")?;
/// # Ok(())
/// # }
/// ```
pub fn git_delete_remote_branch(
    repo_root: &Path,
    remote: &str,
    branch: &str,
) -> Result<(), GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    let branch_clean = branch.strip_prefix("refs/heads/").unwrap_or(branch);
    cmd.args(["push", remote, "--delete", branch_clean]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git push {} --delete {}", remote, branch_clean),
            message: stderr.trim().to_string(),
        });
    }

    Ok(())
}

/// Adds specified files to the Git index and records a commit with the given message.
///
/// Executes `git add <files...>` followed by `git commit -m <message>`.
///
/// # Arguments
///
/// * `repo_root` - Path to the repository root directory.
/// * `files` - List of file paths relative to `repo_root` to stage and commit.
/// * `message` - Commit message text.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_commit_files;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// git_commit_files(Path::new("."), &["Cargo.toml"], "chore: release 0.2.0")?;
/// # Ok(())
/// # }
/// ```
pub fn git_commit_files(repo_root: &Path, files: &[&str], message: &str) -> Result<(), GitError> {
    if files.is_empty() {
        return Ok(());
    }

    let mut add_cmd = Command::new("git");
    add_cmd.current_dir(repo_root);
    add_cmd.arg("add");
    add_cmd.args(files);

    let add_output = add_cmd.output().map_err(GitError::ProcessFailed)?;
    if !add_output.status.success() {
        let stderr = String::from_utf8_lossy(&add_output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git add {}", files.join(" ")),
            message: stderr.trim().to_string(),
        });
    }

    let mut commit_cmd = Command::new("git");
    commit_cmd.current_dir(repo_root);
    commit_cmd.args(["commit", "-m", message]);

    let commit_output = commit_cmd.output().map_err(GitError::ProcessFailed)?;
    if !commit_output.status.success() {
        let stderr = String::from_utf8_lossy(&commit_output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git commit -m {}", message),
            message: stderr.trim().to_string(),
        });
    }

    Ok(())
}

/// Returns the latest tag reachable from the current commit, or `None` if no tags exist.
///
/// Executes `git describe --tags --abbrev=0`.
///
/// # Arguments
///
/// * `repo_root` - Path to the repository root directory.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_get_latest_tag;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// let latest = git_get_latest_tag(Path::new("."))?;
/// if let Some(tag) = latest {
///     println!("Latest tag: {}", tag);
/// }
/// # Ok(())
/// # }
/// ```
pub fn git_get_latest_tag(repo_root: &Path) -> Result<Option<String>, GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    cmd.args(["describe", "--tags", "--abbrev=0"]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if output.status.success() {
        let tag = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if tag.is_empty() {
            Ok(None)
        } else {
            Ok(Some(tag))
        }
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not a git repository") {
            return Err(GitError::NotAGitRepository);
        }
        Ok(None)
    }
}

/// Retrieves all commit messages since the given tag (or all commits up to HEAD if `tag` is `None`).
///
/// Executes `git log <tag>..HEAD --format=%B%x1e` or `git log HEAD --format=%B%x1e`.
/// Splits the output on ASCII 0x1E records, trims whitespace, and filters empty entries.
///
/// # Arguments
///
/// * `repo_root` - Path to the repository root directory.
/// * `tag` - Optional starting tag reference.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_get_commits_since;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// let commits = git_get_commits_since(Path::new("."), Some("v1.0.0"))?;
/// for c in commits {
///     println!("Commit: {}", c);
/// }
/// # Ok(())
/// # }
/// ```
pub fn git_get_commits_since(repo_root: &Path, tag: Option<&str>) -> Result<Vec<String>, GitError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    let range = match tag {
        Some(t) => format!("{}..HEAD", t),
        None => "HEAD".to_string(),
    };
    cmd.args(["log", &range, "--format=%B%x1e"]);

    let output = cmd.output().map_err(GitError::ProcessFailed)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not a git repository") {
            return Err(GitError::NotAGitRepository);
        }
        if stderr.contains("does not have any commits yet") {
            return Ok(Vec::new());
        }
        return Err(GitError::CommandFailed {
            command: format!("git log {}", range),
            message: stderr.trim().to_string(),
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let commits = stdout
        .split('\x1e')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    Ok(commits)
}

/// Detects the repository's default integration branch (`main`, `master`, or current unborn branch).
///
/// Falls back to `"main"` if detection fails or `HEAD` is detached without `main`/`master`.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_detect_default_branch;
///
/// let branch = git_detect_default_branch(Path::new("."));
/// assert!(!branch.is_empty());
/// ```
pub fn git_detect_default_branch(repo_root: &Path) -> String {
    let head_branch = Command::new("git")
        .current_dir(repo_root)
        .args(["symbolic-ref", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(ref branch) = head_branch {
        if branch == "main" || branch == "master" {
            return branch.clone();
        }
    }

    if git_branch_exists(repo_root, "main").unwrap_or(false) {
        return "main".to_string();
    }
    if git_branch_exists(repo_root, "master").unwrap_or(false) {
        return "master".to_string();
    }

    head_branch.unwrap_or_else(|| "main".to_string())
}

/// Returns the configured URL of `remote` (`git remote get-url <remote>`).
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_remote_url;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// let url = git_remote_url(Path::new("."), "origin")?;
/// assert!(!url.is_empty());
/// # Ok(())
/// # }
/// ```
pub fn git_remote_url(repo_root: &Path, remote: &str) -> Result<String, GitError> {
    let output = Command::new("git")
        .current_dir(repo_root)
        .args(["remote", "get-url", remote])
        .output()
        .map_err(GitError::ProcessFailed)?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git remote get-url {}", remote),
            message: stderr.trim().to_string(),
        });
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Returns `true` if `worktree_path` has staged, unstaged, or untracked modifications.
///
/// Executes `git status --porcelain`.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_is_worktree_dirty;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// let dirty = git_is_worktree_dirty(Path::new("."))?;
/// println!("Dirty: {}", dirty);
/// # Ok(())
/// # }
/// ```
pub fn git_is_worktree_dirty(worktree_path: &Path) -> Result<bool, GitError> {
    Ok(!git_is_clean(worktree_path)?)
}

/// Returns the full 40-character SHA-1 commit hash of `HEAD` in `dir` (`git rev-parse HEAD`).
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_head_oid;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// let oid = git_head_oid(Path::new("."))?;
/// assert_eq!(oid.len(), 40);
/// # Ok(())
/// # }
/// ```
pub fn git_head_oid(dir: &Path) -> Result<String, GitError> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .map_err(GitError::ProcessFailed)?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: "git rev-parse HEAD".to_string(),
            message: stderr.trim().to_string(),
        });
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Force-deletes a local branch (`git branch -D <branch>`), safe for squash/rebase-merged PRs.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_delete_branch_force;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// git_delete_branch_force(Path::new("."), "feature/auth")?;
/// # Ok(())
/// # }
/// ```
pub fn git_delete_branch_force(repo_root: &Path, branch: &str) -> Result<(), GitError> {
    let output = Command::new("git")
        .current_dir(repo_root)
        .args(["branch", "-D", branch])
        .output()
        .map_err(GitError::ProcessFailed)?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git branch -D {}", branch),
            message: stderr.trim().to_string(),
        });
    }

    Ok(())
}

/// Pulls `branch` from `remote` using fast-forward only (`git pull --ff-only <remote> <branch>`).
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_pull_ff_only;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// git_pull_ff_only(Path::new("."), "origin", "main")?;
/// # Ok(())
/// # }
/// ```
pub fn git_pull_ff_only(repo_root: &Path, remote: &str, branch: &str) -> Result<(), GitError> {
    let output = Command::new("git")
        .current_dir(repo_root)
        .args(["pull", "--ff-only", remote, branch])
        .output()
        .map_err(GitError::ProcessFailed)?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git pull --ff-only {} {}", remote, branch),
            message: stderr.trim().to_string(),
        });
    }

    Ok(())
}

/// Returns the currently checked-out branch name in `repo_root`, or `None` if `HEAD` is detached.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_current_branch;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// let branch = git_current_branch(Path::new("."))?;
/// println!("Current branch: {:?}", branch);
/// # Ok(())
/// # }
/// ```
pub fn git_current_branch(repo_root: &Path) -> Result<Option<String>, GitError> {
    let output = Command::new("git")
        .current_dir(repo_root)
        .args(["symbolic-ref", "--short", "HEAD"])
        .output()
        .map_err(GitError::ProcessFailed)?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not a git repository") {
            return Err(GitError::NotAGitRepository);
        }
        return Ok(None);
    }

    let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if name.is_empty() {
        Ok(None)
    } else {
        Ok(Some(name))
    }
}

/// Fetches a refspec from `remote` (`git fetch <remote> <refspec>`).
///
/// Used to materialize a forge Pull Request or Merge Request ref into a local branch
/// before attaching a review worktree.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use git_claw::infra::git::git_fetch_refspec;
///
/// # fn run() -> Result<(), git_claw::infra::error::GitError> {
/// git_fetch_refspec(Path::new("."), "origin", "+refs/pull/21/head:refs/heads/pr/21")?;
/// # Ok(())
/// # }
/// ```
pub fn git_fetch_refspec(repo_root: &Path, remote: &str, refspec: &str) -> Result<(), GitError> {
    let output = Command::new("git")
        .current_dir(repo_root)
        .args(["fetch", remote, refspec])
        .output()
        .map_err(GitError::ProcessFailed)?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            command: format!("git fetch {} {}", remote, refspec),
            message: stderr.trim().to_string(),
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_git_detect_default_branch_variants() {
        let dir = tempdir().expect("tempdir");
        let init = Command::new("git")
            .args(["init", "-b", "master"])
            .current_dir(dir.path())
            .output()
            .expect("git init");
        assert!(init.status.success());
        assert_eq!(git_detect_default_branch(dir.path()), "master");

        let dir_trunk = tempdir().expect("tempdir");
        let init_trunk = Command::new("git")
            .args(["init", "-b", "trunk"])
            .current_dir(dir_trunk.path())
            .output()
            .expect("git init trunk");
        assert!(init_trunk.status.success());
        assert_eq!(git_detect_default_branch(dir_trunk.path()), "trunk");
    }

    fn init_test_repo() -> tempfile::TempDir {
        let dir = tempdir().expect("tempdir");
        let init = Command::new("git")
            .args(["init", "-b", "main"])
            .current_dir(dir.path())
            .output()
            .expect("git init");
        assert!(init.status.success());
        let _ = Command::new("git")
            .args(["config", "user.name", "Tester"])
            .current_dir(dir.path())
            .output();
        let _ = Command::new("git")
            .args(["config", "user.email", "tester@test.local"])
            .current_dir(dir.path())
            .output();
        std::fs::write(dir.path().join("README.md"), "hello\n").expect("write readme");
        let add = Command::new("git")
            .args(["add", "."])
            .current_dir(dir.path())
            .output()
            .expect("git add");
        assert!(add.status.success());
        let commit = Command::new("git")
            .args(["commit", "-m", "initial"])
            .current_dir(dir.path())
            .output()
            .expect("git commit");
        assert!(commit.status.success());
        dir
    }

    #[test]
    fn test_git_remote_url_and_missing_remote() {
        let dir = init_test_repo();
        let add = Command::new("git")
            .args(["remote", "add", "origin", "git@github.com:acme/demo.git"])
            .current_dir(dir.path())
            .output()
            .expect("add remote");
        assert!(add.status.success());

        let url = git_remote_url(dir.path(), "origin").expect("remote url");
        assert_eq!(url, "git@github.com:acme/demo.git");
        assert!(git_remote_url(dir.path(), "nonexistent").is_err());
    }

    #[test]
    fn test_git_is_worktree_dirty_and_head_oid() {
        let dir = init_test_repo();
        assert!(!git_is_worktree_dirty(dir.path()).expect("clean check"));

        let oid = git_head_oid(dir.path()).expect("head oid");
        assert_eq!(oid.len(), 40);
        assert!(oid.chars().all(|c| c.is_ascii_hexdigit()));

        std::fs::write(dir.path().join("untracked.txt"), "dirty\n").expect("write dirty");
        assert!(git_is_worktree_dirty(dir.path()).expect("dirty check"));
    }

    #[test]
    fn test_git_delete_branch_force_unmerged() {
        let dir = init_test_repo();
        let checkout = Command::new("git")
            .args(["checkout", "-b", "feature/unmerged"])
            .current_dir(dir.path())
            .output()
            .expect("checkout");
        assert!(checkout.status.success());
        std::fs::write(dir.path().join("extra.txt"), "work\n").expect("write");
        let _ = Command::new("git")
            .args(["add", "."])
            .current_dir(dir.path())
            .output();
        let _ = Command::new("git")
            .args(["commit", "-m", "unmerged work"])
            .current_dir(dir.path())
            .output();
        let back = Command::new("git")
            .args(["checkout", "main"])
            .current_dir(dir.path())
            .output()
            .expect("back to main");
        assert!(back.status.success());

        assert!(git_branch_exists(dir.path(), "feature/unmerged").unwrap());
        git_delete_branch_force(dir.path(), "feature/unmerged").expect("force delete");
        assert!(!git_branch_exists(dir.path(), "feature/unmerged").unwrap());
    }

    #[test]
    fn test_git_pull_ff_only_fast_forwards_main() {
        let bare = tempdir().expect("bare");
        let init_bare = Command::new("git")
            .args(["init", "--bare", "-b", "main"])
            .current_dir(bare.path())
            .output()
            .expect("init bare");
        assert!(init_bare.status.success());

        let repo_a = init_test_repo();
        let _ = Command::new("git")
            .args(["remote", "add", "origin", &bare.path().to_string_lossy()])
            .current_dir(repo_a.path())
            .output();
        let push_a = Command::new("git")
            .args(["push", "-u", "origin", "main"])
            .current_dir(repo_a.path())
            .output()
            .expect("push a");
        assert!(push_a.status.success());

        let repo_b = tempdir().expect("repo b");
        let clone = Command::new("git")
            .args([
                "clone",
                &bare.path().to_string_lossy(),
                &repo_b.path().to_string_lossy(),
            ])
            .output()
            .expect("clone");
        assert!(clone.status.success());
        let _ = Command::new("git")
            .args(["config", "user.name", "Tester"])
            .current_dir(repo_b.path())
            .output();
        let _ = Command::new("git")
            .args(["config", "user.email", "tester@test.local"])
            .current_dir(repo_b.path())
            .output();
        std::fs::write(repo_b.path().join("remote.txt"), "from remote\n").expect("write");
        let _ = Command::new("git")
            .args(["add", "."])
            .current_dir(repo_b.path())
            .output();
        let _ = Command::new("git")
            .args(["commit", "-m", "remote merge"])
            .current_dir(repo_b.path())
            .output();
        let push_b = Command::new("git")
            .args(["push", "origin", "main"])
            .current_dir(repo_b.path())
            .output()
            .expect("push b");
        assert!(push_b.status.success());

        let before = git_head_oid(repo_a.path()).expect("before oid");
        let expected = git_head_oid(repo_b.path()).expect("expected oid");
        assert_ne!(before, expected);

        git_pull_ff_only(repo_a.path(), "origin", "main").expect("pull ff-only");
        let after = git_head_oid(repo_a.path()).expect("after oid");
        assert_eq!(after, expected);
    }
}
