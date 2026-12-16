use git_claw::infra::error::WorktreeError;
use git_claw::infra::worktree::{create_worktree, delete_branch, remove_worktree};
use std::fs;
use std::process::Command;
use tempfile::tempdir;

fn setup_test_git_repo() -> tempfile::TempDir {
    let dir = tempdir().expect("tempdir");
    let path = dir.path();

    let init = Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(path)
        .output()
        .expect("git init");
    assert!(init.status.success());

    // Configure user name and email for commits in temporary repo
    let _ = Command::new("git")
        .args(["config", "user.name", "Tester"])
        .current_dir(path)
        .output();
    let _ = Command::new("git")
        .args(["config", "user.email", "tester@test.local"])
        .current_dir(path)
        .output();

    // Create an initial commit so main branch exists
    let readme = path.join("README.md");
    fs::write(&readme, "# Test Repo").expect("writes readme");

    let add = Command::new("git")
        .args(["add", "README.md"])
        .current_dir(path)
        .output()
        .expect("git add");
    assert!(add.status.success());

    let commit = Command::new("git")
        .args(["commit", "-m", "Initial commit"])
        .current_dir(path)
        .output()
        .expect("git commit");
    assert!(commit.status.success());

    dir
}

#[test]
fn test_create_and_remove_worktree() {
    let repo_dir = setup_test_git_repo();
    let repo_path = repo_dir.path();
    let worktree_dir = tempdir().expect("worktree parent dir");
    let worktree_path = worktree_dir.path().join("worktree-feat");

    create_worktree(repo_path, &worktree_path, "feature/my-feat", "main")
        .expect("creates worktree");

    assert!(worktree_path.exists());
    assert!(worktree_path.join(".git").exists());

    // Remove worktree
    remove_worktree(repo_path, &worktree_path, false).expect("removes worktree");
    assert!(!worktree_path.exists());

    // Delete branch
    delete_branch(repo_path, "feature/my-feat", false).expect("deletes branch");
}

#[test]
fn test_create_worktree_branch_already_exists() {
    let repo_dir = setup_test_git_repo();
    let repo_path = repo_dir.path();
    let worktree_dir = tempdir().expect("worktree parent dir");
    let worktree_path1 = worktree_dir.path().join("wt1");
    let worktree_path2 = worktree_dir.path().join("wt2");

    create_worktree(repo_path, &worktree_path1, "feature/dup", "main").expect("creates first");

    let err = create_worktree(repo_path, &worktree_path2, "feature/dup", "main").unwrap_err();
    assert!(matches!(err, WorktreeError::BranchAlreadyExists(_)));
    assert!(!worktree_path2.exists());
}

#[test]
fn test_git_fetch_refspec_and_create_worktree_from_existing_branch() {
    let bare_dir = tempdir().expect("bare remote");
    let init_bare = Command::new("git")
        .args(["init", "--bare"])
        .current_dir(bare_dir.path())
        .output()
        .expect("git init --bare");
    assert!(init_bare.status.success());

    let repo_dir = setup_test_git_repo();
    let repo_path = repo_dir.path();

    let add_remote = Command::new("git")
        .args([
            "remote",
            "add",
            "origin",
            &bare_dir.path().to_string_lossy(),
        ])
        .current_dir(repo_path)
        .output()
        .expect("git remote add");
    assert!(add_remote.status.success());

    let push_main = Command::new("git")
        .args(["push", "-u", "origin", "main"])
        .current_dir(repo_path)
        .output()
        .expect("git push main");
    assert!(push_main.status.success());

    // Simulate a teammate pushing a PR branch to the bare remote from a separate clone
    let teammate_dir = tempdir().expect("teammate clone");
    let clone = Command::new("git")
        .args([
            "clone",
            &bare_dir.path().to_string_lossy(),
            &teammate_dir.path().to_string_lossy(),
        ])
        .output()
        .expect("git clone");
    assert!(clone.status.success());
    let _ = Command::new("git")
        .args(["config", "user.name", "Teammate"])
        .current_dir(teammate_dir.path())
        .output();
    let _ = Command::new("git")
        .args(["config", "user.email", "teammate@test.local"])
        .current_dir(teammate_dir.path())
        .output();
    assert!(Command::new("git")
        .args(["checkout", "-b", "feature/teammate-pr"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("checkout")
        .status
        .success());
    fs::write(teammate_dir.path().join("REVIEW.txt"), "hello from PR").expect("write review file");
    assert!(Command::new("git")
        .args(["add", "REVIEW.txt"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("add")
        .status
        .success());
    assert!(Command::new("git")
        .args(["commit", "-m", "feat: teammate PR"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("commit")
        .status
        .success());
    assert!(Command::new("git")
        .args(["push", "origin", "HEAD:refs/pull/21/head"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("push pr ref")
        .status
        .success());

    // Fetch PR refspec into a local branch and attach a worktree without -b
    git_claw::infra::git::git_fetch_refspec(
        repo_path,
        "origin",
        "+refs/pull/21/head:refs/heads/pr/21",
    )
    .expect("fetches PR refspec");

    let wt_parent = tempdir().expect("wt parent");
    let wt_path = wt_parent.path().join("pr-21");
    git_claw::infra::worktree::create_worktree_from_existing_branch(repo_path, &wt_path, "pr/21")
        .expect("creates worktree from existing branch");

    assert!(wt_path.join(".git").exists());
    assert_eq!(
        fs::read_to_string(wt_path.join("REVIEW.txt")).expect("reads REVIEW.txt"),
        "hello from PR"
    );

    // Attempting to attach a second worktree to the same already-checked-out branch must fail and roll back
    let wt_path2 = wt_parent.path().join("pr-21-dup");
    assert!(
        git_claw::infra::worktree::create_worktree_from_existing_branch(
            repo_path, &wt_path2, "pr/21"
        )
        .is_err()
    );
    assert!(!wt_path2.exists());
}
