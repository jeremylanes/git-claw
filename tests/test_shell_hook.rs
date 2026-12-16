use assert_cmd::Command;
use git_claw::workflow::generate_shell_hook;
use std::fs;
use std::process::Command as StdCommand;
use tempfile::tempdir;

#[test]
fn test_generate_shell_hook_content() {
    let script = generate_shell_hook("bash");
    assert!(script.contains("claw()"));
    assert!(script.contains("git()"));
    assert!(script.contains("command git-claw cd"));
    assert!(script.contains("cd \"$dest\""));
    assert!(script.contains("should_cd"));
}

#[test]
fn test_cli_shell_hook_command() {
    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.arg("shell-hook")
        .assert()
        .success()
        .stdout(predicates::str::contains("claw()"))
        .stdout(predicates::str::contains("git()"));
}

fn setup_repo() -> (tempfile::TempDir, tempfile::TempDir) {
    let repo_dir = tempdir().expect("repo dir");
    let wt_parent = tempdir().expect("wt parent dir");

    let repo_path = repo_dir.path();
    let init = StdCommand::new("git")
        .args(["init", "-b", "main"])
        .current_dir(repo_path)
        .output()
        .expect("git init");
    assert!(init.status.success());

    let _ = StdCommand::new("git")
        .args(["config", "user.name", "Tester"])
        .current_dir(repo_path)
        .output();
    let _ = StdCommand::new("git")
        .args(["config", "user.email", "tester@test.local"])
        .current_dir(repo_path)
        .output();

    fs::write(repo_path.join("README.md"), "# Test Shell Hook").expect("write readme");
    let config = format!(
        r#"
[project]
main_branch = "main"
worktree_root = "{}"
"#,
        wt_parent.path().display()
    );
    fs::write(repo_path.join(".git-claw.toml"), config).expect("write config");

    let add = StdCommand::new("git")
        .args(["add", "."])
        .current_dir(repo_path)
        .output()
        .expect("git add");
    assert!(add.status.success());

    let commit = StdCommand::new("git")
        .args(["commit", "-m", "Initial commit"])
        .current_dir(repo_path)
        .output()
        .expect("git commit");
    assert!(commit.status.success());

    (repo_dir, wt_parent)
}

#[test]
fn test_shell_hook_execution_in_bash() {
    let (repo_dir, wt_parent) = setup_repo();
    let repo_path = repo_dir.path();
    let canonical_root = repo_path.canonicalize().expect("canonicalize");

    // Locate the built git-claw debug binary
    let bin_path = assert_cmd::cargo::cargo_bin("git-claw");
    let bin_dir = bin_path.parent().expect("bin dir");

    // Create a bash script that sources the hook and runs claw feature start
    let hook_script = generate_shell_hook("bash");
    let test_script = format!(
        r#"
export PATH="{}:$PATH"
{}

cd "{}"
claw feature start auto-nav
echo "AFTER_NO_CD: $(pwd)"
claw feature start auto-nav-cd --cd
echo "AFTER_CD: $(pwd)"
"#,
        bin_dir.display(),
        hook_script,
        repo_path.display()
    );

    let output = StdCommand::new("bash")
        .args(["-c", &test_script])
        .output()
        .expect("run bash");

    assert!(
        output.status.success(),
        "bash execution failed: stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let expected_dest = wt_parent.path().join("auto-nav-cd");
    let canonical_dest = expected_dest
        .canonicalize()
        .unwrap_or_else(|_| expected_dest.clone());

    // Verify without --cd shell remains in repo_path, and with --cd navigates to expected_dest
    assert!(
        stdout.contains(&format!("AFTER_NO_CD: {}", canonical_root.display()))
            || stdout.contains(&format!("AFTER_NO_CD: {}", repo_path.display())),
        "expected stdout without --cd to remain in repo dir {}, got:\n{}",
        repo_path.display(),
        stdout
    );
    assert!(
        stdout.contains(&format!("AFTER_CD: {}", expected_dest.display()))
            || stdout.contains(&format!("AFTER_CD: {}", canonical_dest.display())),
        "expected stdout with --cd to contain navigated dir {}, got:\n{}",
        expected_dest.display(),
        stdout
    );
}

#[test]
fn test_generate_shell_hook_fish_content() {
    let script = generate_shell_hook("fish");
    assert!(script.contains("function claw"));
    assert!(script.contains("function git"));
    assert!(script.contains("command git-claw cd"));
    assert!(script.contains("test \"$argv[2]\" = \"start\""));
    assert!(script.contains("test \"$argv[1]\" = \"finish\""));
    assert!(script.contains("test \"$argv[2]\" = \"drop\""));
    assert!(script.contains("main_dest"));
    assert!(script.contains("not test -d \"$PWD\""));
    assert!(script.contains("should_cd"));
}

#[test]
fn test_generate_shell_hook_bash_auto_cd_finish() {
    let script = generate_shell_hook("bash");
    assert!(script.contains("claw()"));
    assert!(script.contains("git()"));
    assert!(script.contains("[ \"$1\" = \"finish\" ]"));
    assert!(script.contains("[ \"$2\" = \"drop\" ]"));
    assert!(script.contains(
        "main_dest=\"$(command git-claw cd main 2>/dev/null || command git-claw cd 2>/dev/null)\""
    ));
    assert!(script.contains("[ ! -d \"$PWD\" ]"));
}

#[test]
fn test_cli_shell_hook_fish_command() {
    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.args(["shell-hook", "fish"])
        .assert()
        .success()
        .stdout(predicates::str::contains("function claw"))
        .stdout(predicates::str::contains("function git"));
}

#[test]
fn test_shell_hook_finish_auto_cd_in_bash() {
    let (repo_dir, wt_parent) = setup_repo();
    let repo_path = repo_dir.path();
    let canonical_root = repo_path.canonicalize().expect("canonicalize");

    let bin_path = assert_cmd::cargo::cargo_bin("git-claw");
    let bin_dir = bin_path.parent().expect("bin dir");

    let hook_script = generate_shell_hook("bash");
    let test_script = format!(
        r#"
export PATH="{}:$PATH"
{}

cd "{}"
claw feature start finish-nav --cd
worktree_dir="$(pwd)"
echo "WORKTREE_DIR: $worktree_dir"
claw finish
echo "FINAL_DIR: $(pwd)"
"#,
        bin_dir.display(),
        hook_script,
        repo_path.display()
    );

    let output = StdCommand::new("bash")
        .args(["-c", &test_script])
        .output()
        .expect("run bash");

    assert!(
        output.status.success(),
        "bash execution failed: stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let expected_wt = wt_parent.path().join("finish-nav");
    let canonical_wt = expected_wt
        .canonicalize()
        .unwrap_or_else(|_| expected_wt.clone());

    assert!(
        stdout.contains(&format!("WORKTREE_DIR: {}", expected_wt.display()))
            || stdout.contains(&format!("WORKTREE_DIR: {}", canonical_wt.display())),
        "expected stdout to contain worktree dir {}, got:\n{}",
        expected_wt.display(),
        stdout
    );

    assert!(
        stdout.contains(&format!("FINAL_DIR: {}", canonical_root.display()))
            || stdout.contains(&format!("FINAL_DIR: {}", repo_path.display())),
        "expected stdout to contain final dir {}, got:\n{}",
        canonical_root.display(),
        stdout
    );
}

#[test]
fn test_shell_hook_finish_auto_cd_in_fish() {
    if StdCommand::new("fish").arg("--version").output().is_err() {
        return;
    }

    let (repo_dir, wt_parent) = setup_repo();
    let repo_path = repo_dir.path();
    let canonical_root = repo_path.canonicalize().expect("canonicalize");

    let bin_path = assert_cmd::cargo::cargo_bin("git-claw");
    let bin_dir = bin_path.parent().expect("bin dir");

    let hook_script = generate_shell_hook("fish");
    let test_script = format!(
        r#"
set -gx PATH "{}" $PATH
{}

cd "{}"
claw feature start fish-nav --cd
echo "WORKTREE_DIR: " (pwd)
claw finish
echo "FINAL_DIR: " (pwd)
"#,
        bin_dir.display(),
        hook_script,
        repo_path.display()
    );

    let output = StdCommand::new("fish")
        .args(["-c", &test_script])
        .output()
        .expect("run fish");

    assert!(
        output.status.success(),
        "fish execution failed: stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let expected_wt = wt_parent.path().join("fish-nav");
    let canonical_wt = expected_wt
        .canonicalize()
        .unwrap_or_else(|_| expected_wt.clone());

    assert!(
        stdout.contains(&format!("WORKTREE_DIR:  {}", expected_wt.display()))
            || stdout.contains(&format!("WORKTREE_DIR:  {}", canonical_wt.display())),
        "expected stdout to contain worktree dir {}, got:\n{}",
        expected_wt.display(),
        stdout
    );

    assert!(
        stdout.contains(&format!("FINAL_DIR:  {}", canonical_root.display()))
            || stdout.contains(&format!("FINAL_DIR:  {}", repo_path.display())),
        "expected stdout to contain final dir {}, got:\n{}",
        canonical_root.display(),
        stdout
    );
}

#[test]
fn test_shell_hook_git_claw_finish_with_name_in_fish() {
    if StdCommand::new("fish").arg("--version").output().is_err() {
        return;
    }

    let (repo_dir, wt_parent) = setup_repo();
    let repo_path = repo_dir.path();
    let canonical_root = repo_path.canonicalize().expect("canonicalize");

    let bin_path = assert_cmd::cargo::cargo_bin("git-claw");
    let bin_dir = bin_path.parent().expect("bin dir");

    let hook_script = generate_shell_hook("fish");
    let test_script = format!(
        r#"
set -gx PATH "{}" $PATH
{}

cd "{}"
git claw feature start fish-name-nav --cd
echo "WORKTREE_DIR: " (pwd)
git claw finish fish-name-nav
echo "FINAL_DIR: " (pwd)
"#,
        bin_dir.display(),
        hook_script,
        repo_path.display()
    );

    let output = StdCommand::new("fish")
        .args(["-c", &test_script])
        .output()
        .expect("run fish");

    assert!(
        output.status.success(),
        "fish execution failed: stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let expected_wt = wt_parent.path().join("fish-name-nav");
    let canonical_wt = expected_wt
        .canonicalize()
        .unwrap_or_else(|_| expected_wt.clone());

    assert!(
        stdout.contains(&format!("WORKTREE_DIR:  {}", expected_wt.display()))
            || stdout.contains(&format!("WORKTREE_DIR:  {}", canonical_wt.display())),
        "expected stdout to contain worktree dir {}, got:\n{}",
        expected_wt.display(),
        stdout
    );

    assert!(
        stdout.contains(&format!("FINAL_DIR:  {}", canonical_root.display()))
            || stdout.contains(&format!("FINAL_DIR:  {}", repo_path.display())),
        "expected stdout to contain final dir {}, got:\n{}",
        canonical_root.display(),
        stdout
    );
}

#[test]
fn test_shell_hook_execution_in_fish() {
    if StdCommand::new("fish").arg("--version").output().is_err() {
        return;
    }

    let (repo_dir, wt_parent) = setup_repo();
    let repo_path = repo_dir.path();
    let canonical_root = repo_path.canonicalize().expect("canonicalize");

    let bin_path = assert_cmd::cargo::cargo_bin("git-claw");
    let bin_dir = bin_path.parent().expect("bin dir");

    let hook_script = generate_shell_hook("fish");
    let test_script = format!(
        r#"
set -gx PATH "{}" $PATH
{}

cd "{}"
claw feature start fish-no-cd
echo "AFTER_NO_CD: " (pwd)
claw feature start fish-with-cd --cd
echo "AFTER_CD: " (pwd)
"#,
        bin_dir.display(),
        hook_script,
        repo_path.display()
    );

    let output = StdCommand::new("fish")
        .args(["-c", &test_script])
        .output()
        .expect("run fish");

    assert!(
        output.status.success(),
        "fish execution failed: stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let expected_dest = wt_parent.path().join("fish-with-cd");
    let canonical_dest = expected_dest
        .canonicalize()
        .unwrap_or_else(|_| expected_dest.clone());

    assert!(
        stdout.contains(&format!("AFTER_NO_CD:  {}", canonical_root.display()))
            || stdout.contains(&format!("AFTER_NO_CD:  {}", repo_path.display())),
        "expected fish without --cd to remain in repo dir {}, got:\n{}",
        repo_path.display(),
        stdout
    );
    assert!(
        stdout.contains(&format!("AFTER_CD:  {}", expected_dest.display()))
            || stdout.contains(&format!("AFTER_CD:  {}", canonical_dest.display())),
        "expected fish with --cd to contain navigated dir {}, got:\n{}",
        expected_dest.display(),
        stdout
    );
}

#[test]
fn test_shell_hook_auto_env_in_bash() {
    let wt_dir = tempdir().expect("wt dir");
    let backend_dir = wt_dir.path().join("backend/src");
    let outside_dir = tempdir().expect("outside dir");
    fs::create_dir_all(&backend_dir).expect("create backend/src");

    let env_content = format!(
        "# generated\nCLAW_SLOT_ID=2\nPORT=8002\nCLAW_DEFAULT_PORT=8002\nCLAW_PYTHONPATH=/tmp/claw-shim\nPATH={}/.venv/bin:$PATH\n",
        wt_dir.path().display()
    );
    fs::write(wt_dir.path().join(".env.worktree"), env_content).expect("write .env.worktree");

    let hook_script = generate_shell_hook("bash");
    assert!(hook_script.contains("_claw_auto_env"));
    assert!(hook_script.contains("chpwd_functions"));
    assert!(hook_script.contains("PROMPT_COMMAND"));

    let test_script = format!(
        r#"
export PYTHONPATH="/existing/py"
{}

cd "{}"
eval "$PROMPT_COMMAND"
echo "IN_SLOT=$CLAW_SLOT_ID"
echo "IN_PORT=$PORT"
echo "IN_DEF=$CLAW_DEFAULT_PORT"
echo "IN_PY=$PYTHONPATH"
case "$PATH" in *'$PATH'*) echo "IN_PATH_HAS_LITERAL=YES" ;; *) echo "IN_PATH_HAS_LITERAL=NO" ;; esac

cd "{}"
eval "$PROMPT_COMMAND"
echo "OUT_SLOT=${{CLAW_SLOT_ID:-UNSET}}"
echo "OUT_PORT=${{PORT:-UNSET}}"
echo "OUT_DEF=${{CLAW_DEFAULT_PORT:-UNSET}}"
echo "OUT_PY=${{PYTHONPATH:-UNSET}}"
"#,
        hook_script,
        backend_dir.display(),
        outside_dir.path().display()
    );

    let output = StdCommand::new("bash")
        .args(["-c", &test_script])
        .output()
        .expect("run bash");

    assert!(
        output.status.success(),
        "bash failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("IN_SLOT=2"),
        "expected IN_SLOT=2, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("IN_PORT=8002"),
        "expected IN_PORT=8002, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("IN_DEF=8002"),
        "expected IN_DEF=8002, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("IN_PY=/tmp/claw-shim:/existing/py"),
        "expected prepended PYTHONPATH, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("IN_PATH_HAS_LITERAL=NO"),
        "PATH must not contain literal $PATH, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("OUT_SLOT=UNSET"),
        "expected OUT_SLOT=UNSET, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("OUT_PORT=UNSET"),
        "expected OUT_PORT=UNSET, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("OUT_DEF=UNSET"),
        "expected OUT_DEF=UNSET, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("OUT_PY=/existing/py"),
        "expected restored PYTHONPATH, got:\n{}",
        stdout
    );
}

#[test]
fn test_shell_hook_auto_env_in_fish() {
    if StdCommand::new("fish").arg("--version").output().is_err() {
        return;
    }

    let wt_dir = tempdir().expect("wt dir");
    let backend_dir = wt_dir.path().join("backend/src");
    let outside_dir = tempdir().expect("outside dir");
    fs::create_dir_all(&backend_dir).expect("create backend/src");

    let env_content = format!(
        "# generated\nCLAW_SLOT_ID=3\nPORT=8003\nCLAW_DEFAULT_PORT=8003\nCLAW_PYTHONPATH=/tmp/claw-shim-fish\nPATH={}/.venv/bin:$PATH\n",
        wt_dir.path().display()
    );
    fs::write(wt_dir.path().join(".env.worktree"), env_content).expect("write .env.worktree");

    let hook_script = generate_shell_hook("fish");
    assert!(hook_script.contains("function _claw_auto_env --on-variable PWD"));

    let test_script = format!(
        r#"
set -gx PYTHONPATH "/existing/fish-py"
{}

cd "{}"
echo "IN_SLOT=$CLAW_SLOT_ID"
echo "IN_PORT=$PORT"
echo "IN_DEF=$CLAW_DEFAULT_PORT"
echo "IN_PY=$PYTHONPATH"

cd "{}"
if set -q CLAW_SLOT_ID
    echo "OUT_SLOT=$CLAW_SLOT_ID"
else
    echo "OUT_SLOT=UNSET"
end
if set -q PORT
    echo "OUT_PORT=$PORT"
else
    echo "OUT_PORT=UNSET"
end
if set -q CLAW_DEFAULT_PORT
    echo "OUT_DEF=$CLAW_DEFAULT_PORT"
else
    echo "OUT_DEF=UNSET"
end
echo "OUT_PY=$PYTHONPATH"
"#,
        hook_script,
        backend_dir.display(),
        outside_dir.path().display()
    );

    let output = StdCommand::new("fish")
        .args(["-c", &test_script])
        .output()
        .expect("run fish");

    assert!(
        output.status.success(),
        "fish failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("IN_SLOT=3"),
        "expected IN_SLOT=3, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("IN_PORT=8003"),
        "expected IN_PORT=8003, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("IN_DEF=8003"),
        "expected IN_DEF=8003, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("IN_PY=/tmp/claw-shim-fish:/existing/fish-py"),
        "expected prepended PYTHONPATH, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("OUT_SLOT=UNSET"),
        "expected OUT_SLOT=UNSET, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("OUT_PORT=UNSET"),
        "expected OUT_PORT=UNSET, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("OUT_DEF=UNSET"),
        "expected OUT_DEF=UNSET, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains("OUT_PY=/existing/fish-py"),
        "expected restored PYTHONPATH, got:\n{}",
        stdout
    );
}

#[test]
fn test_generate_shell_hook_pr_sync_merge_content() {
    let bash = generate_shell_hook("bash");
    assert!(bash.contains("[ \"$1\" = \"pr\" ]"));
    assert!(bash.contains("[ \"$1\" = \"pull-request\" ]"));
    assert!(bash.contains("[ \"$1\" = \"mr\" ]"));
    assert!(bash.contains("[ \"$2\" = \"sync\" ]"));
    assert!(bash.contains("[ \"$2\" = \"merge\" ]"));

    let fish = generate_shell_hook("fish");
    assert!(fish.contains("contains -- \"$argv[1]\" pr pull-request mr"));
    assert!(fish.contains("contains -- \"$argv[2]\" sync merge"));
}

fn setup_repo_for_pr_shell_hook() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    tempfile::TempDir,
    tempfile::TempDir,
) {
    let remote_dir = tempdir().expect("remote dir");
    let repo_dir = tempdir().expect("repo dir");
    let wt_parent = tempdir().expect("wt parent dir");
    let fake_bin = tempdir().expect("fake bin dir");

    let init_remote = StdCommand::new("git")
        .args(["init", "--bare", "-b", "main"])
        .current_dir(remote_dir.path())
        .output()
        .expect("git init bare");
    assert!(init_remote.status.success());

    let repo_path = repo_dir.path();
    let init = StdCommand::new("git")
        .args(["init", "-b", "main"])
        .current_dir(repo_path)
        .output()
        .expect("git init");
    assert!(init.status.success());

    let _ = StdCommand::new("git")
        .args(["config", "user.name", "Tester"])
        .current_dir(repo_path)
        .output();
    let _ = StdCommand::new("git")
        .args(["config", "user.email", "tester@test.local"])
        .current_dir(repo_path)
        .output();
    let add_remote = StdCommand::new("git")
        .args([
            "remote",
            "add",
            "origin",
            &remote_dir.path().to_string_lossy(),
        ])
        .current_dir(repo_path)
        .output()
        .expect("add remote");
    assert!(add_remote.status.success());

    fs::write(repo_path.join("README.md"), "# PR Shell Hook\n").expect("write readme");
    let config = format!(
        "[project]\nmain_branch = \"main\"\nworktree_root = \"{}\"\npr_provider = \"github\"\n",
        wt_parent.path().display()
    );
    fs::write(repo_path.join(".git-claw.toml"), config).expect("write config");

    let add = StdCommand::new("git")
        .args(["add", "."])
        .current_dir(repo_path)
        .output()
        .expect("git add");
    assert!(add.status.success());
    let commit = StdCommand::new("git")
        .args(["commit", "-m", "Initial"])
        .current_dir(repo_path)
        .output()
        .expect("git commit");
    assert!(commit.status.success());
    let push = StdCommand::new("git")
        .args(["push", "-u", "origin", "main"])
        .current_dir(repo_path)
        .output()
        .expect("push main");
    assert!(push.status.success());

    // Create a mock `gh` CLI script returning MERGED for feature/sync-nav and OPEN for feature/merge-nav
    let mock_gh = fake_bin.path().join("gh");
    let script = r#"#!/bin/sh
if [ "$1" = "pr" ] && [ "$2" = "view" ]; then
    branch="$3"
    if [ "$branch" = "feature/sync-nav" ]; then
        printf '{"number":10,"url":"https://github.com/acme/demo/pull/10","headRefName":"feature/sync-nav","baseRefName":"main","state":"MERGED","isDraft":false,"reviewDecision":"APPROVED","mergeable":"UNKNOWN","headRefOid":"","statusCheckRollup":[]}\n'
        exit 0
    elif [ "$branch" = "feature/merge-nav" ]; then
        printf '{"number":11,"url":"https://github.com/acme/demo/pull/11","headRefName":"feature/merge-nav","baseRefName":"main","state":"OPEN","isDraft":false,"reviewDecision":"APPROVED","mergeable":"MERGEABLE","headRefOid":"","statusCheckRollup":[]}\n'
        exit 0
    fi
fi
if [ "$1" = "pr" ] && [ "$2" = "merge" ]; then
    exit 0
fi
echo "no pull requests found" >&2
exit 1
"#;
    fs::write(&mock_gh, script).expect("write mock gh");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&mock_gh, fs::Permissions::from_mode(0o755)).expect("chmod mock gh");
    }

    (remote_dir, repo_dir, wt_parent, fake_bin)
}

#[test]
fn test_shell_hook_pr_sync_and_merge_auto_cd_in_bash() {
    let (_remote_dir, repo_dir, wt_parent, fake_bin) = setup_repo_for_pr_shell_hook();
    let repo_path = repo_dir.path();
    let canonical_root = repo_path.canonicalize().expect("canonicalize");

    let bin_path = assert_cmd::cargo::cargo_bin("git-claw");
    let bin_dir = bin_path.parent().expect("bin dir");

    let hook_script = generate_shell_hook("bash");
    let test_script = format!(
        r#"
export PATH="{}:{}:$PATH"
{}

cd "{}"
git claw feature start sync-nav --cd
echo "SYNC_WT: $(pwd)"
git claw pr sync
echo "AFTER_SYNC: $(pwd)"

git claw feature start merge-nav --cd
echo "MERGE_WT: $(pwd)"
git claw mr merge --squash
echo "AFTER_MERGE: $(pwd)"
"#,
        fake_bin.path().display(),
        bin_dir.display(),
        hook_script,
        repo_path.display()
    );

    let output = StdCommand::new("bash")
        .args(["-c", &test_script])
        .output()
        .expect("run bash");

    assert!(
        output.status.success(),
        "bash failed: stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let sync_wt = wt_parent.path().join("sync-nav");
    let merge_wt = wt_parent.path().join("merge-nav");
    assert!(!sync_wt.exists());
    assert!(!merge_wt.exists());

    assert!(
        stdout.contains(&format!("AFTER_SYNC: {}", canonical_root.display()))
            || stdout.contains(&format!("AFTER_SYNC: {}", repo_path.display())),
        "expected auto-cd back to main after pr sync, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains(&format!("AFTER_MERGE: {}", canonical_root.display()))
            || stdout.contains(&format!("AFTER_MERGE: {}", repo_path.display())),
        "expected auto-cd back to main after mr merge, got:\n{}",
        stdout
    );
}

#[test]
fn test_shell_hook_pr_sync_auto_cd_in_fish() {
    if StdCommand::new("fish").arg("--version").output().is_err() {
        return;
    }

    let (_remote_dir, repo_dir, wt_parent, fake_bin) = setup_repo_for_pr_shell_hook();
    let repo_path = repo_dir.path();
    let canonical_root = repo_path.canonicalize().expect("canonicalize");

    let bin_path = assert_cmd::cargo::cargo_bin("git-claw");
    let bin_dir = bin_path.parent().expect("bin dir");

    let hook_script = generate_shell_hook("fish");
    let test_script = format!(
        r#"
set -gx PATH "{}" "{}" $PATH
{}

cd "{}"
git claw feature start sync-nav --cd
echo "SYNC_WT: " (pwd)
git claw pr sync
echo "AFTER_SYNC: " (pwd)
"#,
        fake_bin.path().display(),
        bin_dir.display(),
        hook_script,
        repo_path.display()
    );

    let output = StdCommand::new("fish")
        .args(["-c", &test_script])
        .output()
        .expect("run fish");

    assert!(
        output.status.success(),
        "fish failed: stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!wt_parent.path().join("sync-nav").exists());
    assert!(
        stdout.contains(&format!("AFTER_SYNC:  {}", canonical_root.display()))
            || stdout.contains(&format!("AFTER_SYNC:  {}", repo_path.display())),
        "expected fish auto-cd back to main after pr sync, got:\n{}",
        stdout
    );
}

#[test]
fn test_generate_shell_hook_issue_start_content() {
    let bash = generate_shell_hook("bash");
    assert!(bash.contains("[ \"$1\" = \"issue\" ]"));
    assert!(bash.contains("[ \"$1\" = \"issues\" ]"));

    let fish = generate_shell_hook("fish");
    assert!(fish.contains("contains -- \"$argv[1]\" issue issues"));
}

fn setup_repo_for_issue_shell_hook() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    tempfile::TempDir,
    tempfile::TempDir,
) {
    let (remote_dir, repo_dir, wt_parent, fake_bin) = setup_repo_for_pr_shell_hook();

    let mock_gh = fake_bin.path().join("gh");
    let script = r#"#!/bin/sh
if [ "$1" = "issue" ] && [ "$2" = "view" ]; then
    num="$3"
    if [ "$num" = "42" ]; then
        printf '{"number":42,"title":"Fix login crash","body":"Details","state":"OPEN","url":"https://github.com/acme/demo/issues/42","labels":[{"name":"bug"}],"assignees":[]}\n'
        exit 0
    elif [ "$num" = "43" ]; then
        printf '{"number":43,"title":"Add feature flag","body":"Body","state":"OPEN","url":"https://github.com/acme/demo/issues/43","labels":[{"name":"enhancement"}],"assignees":[]}\n'
        exit 0
    elif [ "$num" = "44" ]; then
        printf '{"number":44,"title":"No cd issue","body":"","state":"OPEN","url":"https://github.com/acme/demo/issues/44","labels":[],"assignees":[]}\n'
        exit 0
    fi
fi
echo "issue not found" >&2
exit 1
"#;
    fs::write(&mock_gh, script).expect("write mock gh for issue");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&mock_gh, fs::Permissions::from_mode(0o755)).expect("chmod mock gh");
    }

    (remote_dir, repo_dir, wt_parent, fake_bin)
}

#[test]
fn test_shell_hook_issue_start_auto_cd_in_bash() {
    let (_remote_dir, repo_dir, wt_parent, fake_bin) = setup_repo_for_issue_shell_hook();
    let repo_path = repo_dir.path();
    let canonical_root = repo_path.canonicalize().expect("canonicalize");

    let bin_path = assert_cmd::cargo::cargo_bin("git-claw");
    let bin_dir = bin_path.parent().expect("bin dir");

    let hook_script = generate_shell_hook("bash");
    let test_script = format!(
        r#"
export PATH="{}:{}:$PATH"
{}

cd "{}"
git claw issue start 44
echo "AFTER_NO_CD: $(pwd)"

git claw issue start --type bugfix 42 --cd
echo "AFTER_42_CD: $(pwd)"

cd "{}"
tmp_json="{}/issue43.json"
git claw issues start --type=feature --name custom-issue 43 --cd --json > "$tmp_json"
echo "AFTER_43_CD: $(pwd)"
echo "JSON_OUT: $(cat "$tmp_json")"
"#,
        fake_bin.path().display(),
        bin_dir.display(),
        hook_script,
        repo_path.display(),
        repo_path.display(),
        fake_bin.path().display()
    );

    let output = StdCommand::new("bash")
        .args(["-c", &test_script])
        .output()
        .expect("run bash");

    assert!(
        output.status.success(),
        "bash failed: stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let wt42 = wt_parent.path().join("42-fix-login-crash");
    let wt42_canon = wt42.canonicalize().unwrap_or_else(|_| wt42.clone());
    let wt43 = wt_parent.path().join("custom-issue");
    let wt43_canon = wt43.canonicalize().unwrap_or_else(|_| wt43.clone());

    assert!(
        stdout.contains(&format!("AFTER_NO_CD: {}", canonical_root.display()))
            || stdout.contains(&format!("AFTER_NO_CD: {}", repo_path.display())),
        "expected no --cd to stay in repo root, got:\n{}",
        stdout
    );
    assert!(
        stdout.contains(&format!("AFTER_42_CD: {}", wt42.display()))
            || stdout.contains(&format!("AFTER_42_CD: {}", wt42_canon.display())),
        "expected issue start --type bugfix 42 --cd to enter {}, got:\n{}",
        wt42.display(),
        stdout
    );
    assert!(
        stdout.contains(&format!("AFTER_43_CD: {}", wt43.display()))
            || stdout.contains(&format!("AFTER_43_CD: {}", wt43_canon.display())),
        "expected issues start --name custom-issue 43 --cd to enter {}, got:\n{}",
        wt43.display(),
        stdout
    );
    assert!(
        stdout.contains("\"issue_number\": 43"),
        "expected valid JSON output for issue 43, got:\n{}",
        stdout
    );
}

#[test]
fn test_shell_hook_issue_start_auto_cd_in_fish() {
    if StdCommand::new("fish").arg("--version").output().is_err() {
        return;
    }

    let (_remote_dir, repo_dir, wt_parent, fake_bin) = setup_repo_for_issue_shell_hook();
    let repo_path = repo_dir.path();

    let bin_path = assert_cmd::cargo::cargo_bin("git-claw");
    let bin_dir = bin_path.parent().expect("bin dir");

    let hook_script = generate_shell_hook("fish");
    let test_script = format!(
        r#"
set -gx PATH "{}" "{}" $PATH
{}

cd "{}"
git claw issue start --type bugfix 42 --cd
echo "AFTER_42_CD: " (pwd)
"#,
        fake_bin.path().display(),
        bin_dir.display(),
        hook_script,
        repo_path.display()
    );

    let output = StdCommand::new("fish")
        .args(["-c", &test_script])
        .output()
        .expect("run fish");

    assert!(
        output.status.success(),
        "fish failed: stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let wt42 = wt_parent.path().join("42-fix-login-crash");
    let wt42_canon = wt42.canonicalize().unwrap_or_else(|_| wt42.clone());
    assert!(
        stdout.contains(&format!("AFTER_42_CD:  {}", wt42.display()))
            || stdout.contains(&format!("AFTER_42_CD:  {}", wt42_canon.display())),
        "expected fish issue start --type bugfix 42 --cd to enter {}, got:\n{}",
        wt42.display(),
        stdout
    );
}

fn setup_repo_for_pr_checkout_shell_hook() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    tempfile::TempDir,
    tempfile::TempDir,
) {
    let (remote_dir, repo_dir, wt_parent, fake_bin) = setup_repo_for_pr_shell_hook();

    // Push two teammate PR refs (refs/pull/21/head and refs/pull/22/head) to the bare remote
    let teammate_dir = tempdir().expect("teammate clone");
    assert!(StdCommand::new("git")
        .args([
            "clone",
            &remote_dir.path().to_string_lossy(),
            &teammate_dir.path().to_string_lossy(),
        ])
        .output()
        .expect("clone")
        .status
        .success());
    let _ = StdCommand::new("git")
        .args(["config", "user.name", "Alice"])
        .current_dir(teammate_dir.path())
        .output();
    let _ = StdCommand::new("git")
        .args(["config", "user.email", "alice@test.local"])
        .current_dir(teammate_dir.path())
        .output();
    assert!(StdCommand::new("git")
        .args(["checkout", "-b", "feature/pr-21"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("checkout 21")
        .status
        .success());
    fs::write(teammate_dir.path().join("PR21.txt"), "pr 21").expect("write 21");
    assert!(StdCommand::new("git")
        .args(["add", "PR21.txt"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("add 21")
        .status
        .success());
    assert!(StdCommand::new("git")
        .args(["commit", "-m", "feat: pr 21"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("commit 21")
        .status
        .success());
    assert!(StdCommand::new("git")
        .args(["push", "origin", "HEAD:refs/pull/21/head"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("push 21")
        .status
        .success());

    assert!(StdCommand::new("git")
        .args(["checkout", "-b", "feature/pr-22", "main"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("checkout 22")
        .status
        .success());
    fs::write(teammate_dir.path().join("PR22.txt"), "pr 22").expect("write 22");
    assert!(StdCommand::new("git")
        .args(["add", "PR22.txt"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("add 22")
        .status
        .success());
    assert!(StdCommand::new("git")
        .args(["commit", "-m", "feat: pr 22"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("commit 22")
        .status
        .success());
    assert!(StdCommand::new("git")
        .args(["push", "origin", "HEAD:refs/pull/22/head"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("push 22")
        .status
        .success());

    let mock_gh = fake_bin.path().join("gh");
    let script = r#"#!/bin/sh
if [ "$1" = "pr" ] && [ "$2" = "view" ]; then
    target="$3"
    if [ "$target" = "21" ]; then
        printf '{"number":21,"url":"https://github.com/acme/demo/pull/21","title":"PR 21","author":{"login":"alice"},"headRefName":"feature/pr-21","baseRefName":"main","state":"OPEN","isDraft":false,"reviewDecision":"REVIEW_REQUIRED","mergeable":"MERGEABLE","headRefOid":"","statusCheckRollup":[]}\n'
        exit 0
    elif [ "$target" = "22" ]; then
        printf '{"number":22,"url":"https://github.com/acme/demo/pull/22","title":"PR 22","author":{"login":"bob"},"headRefName":"feature/pr-22","baseRefName":"main","state":"OPEN","isDraft":false,"reviewDecision":"REVIEW_REQUIRED","mergeable":"MERGEABLE","headRefOid":"","statusCheckRollup":[]}\n'
        exit 0
    fi
fi
exit 1
"#;
    fs::write(&mock_gh, script).expect("write mock gh");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&mock_gh, fs::Permissions::from_mode(0o755)).expect("chmod mock gh");
    }

    (remote_dir, repo_dir, wt_parent, fake_bin)
}

#[test]
fn test_shell_hook_pr_checkout_cd_in_bash() {
    let (_remote_dir, repo_dir, wt_parent, fake_bin) = setup_repo_for_pr_checkout_shell_hook();
    let repo_path = repo_dir.path();

    let bin_path = assert_cmd::cargo::cargo_bin("git-claw");
    let bin_dir = bin_path.parent().expect("bin dir");

    let hook_script = generate_shell_hook("bash");
    let test_script = format!(
        r#"
export PATH="{}:{}:$PATH"
{}

cd "{}"
git claw pr checkout 21 --cd
echo "AFTER_21_CD: $(pwd)"
cd "{}"
git claw mr checkout --remote origin 22 --name review-22 --cd
echo "AFTER_22_CD: $(pwd)"
"#,
        fake_bin.path().display(),
        bin_dir.display(),
        hook_script,
        repo_path.display(),
        repo_path.display()
    );

    let output = StdCommand::new("bash")
        .args(["-c", &test_script])
        .output()
        .expect("run bash");

    assert!(
        output.status.success(),
        "bash failed: stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let wt21 = wt_parent.path().join("pr-21");
    let wt21_canon = wt21.canonicalize().unwrap_or_else(|_| wt21.clone());
    let wt22 = wt_parent.path().join("review-22");
    let wt22_canon = wt22.canonicalize().unwrap_or_else(|_| wt22.clone());

    assert!(
        stdout.contains(&format!("AFTER_21_CD: {}", wt21.display()))
            || stdout.contains(&format!("AFTER_21_CD: {}", wt21_canon.display())),
        "expected bash pr checkout 21 --cd to enter {}, got:\n{}",
        wt21.display(),
        stdout
    );
    assert!(
        stdout.contains(&format!("AFTER_22_CD: {}", wt22.display()))
            || stdout.contains(&format!("AFTER_22_CD: {}", wt22_canon.display())),
        "expected bash mr checkout 22 --name review-22 --cd to enter {}, got:\n{}",
        wt22.display(),
        stdout
    );
}

#[test]
fn test_shell_hook_pr_checkout_cd_in_fish() {
    if StdCommand::new("fish").arg("--version").output().is_err() {
        return;
    }

    let (_remote_dir, repo_dir, wt_parent, fake_bin) = setup_repo_for_pr_checkout_shell_hook();
    let repo_path = repo_dir.path();

    let bin_path = assert_cmd::cargo::cargo_bin("git-claw");
    let bin_dir = bin_path.parent().expect("bin dir");

    let hook_script = generate_shell_hook("fish");
    let test_script = format!(
        r#"
set -gx PATH "{}" "{}" $PATH
{}

cd "{}"
git claw pr checkout 21 --cd
echo "AFTER_21_CD: " (pwd)
"#,
        fake_bin.path().display(),
        bin_dir.display(),
        hook_script,
        repo_path.display()
    );

    let output = StdCommand::new("fish")
        .args(["-c", &test_script])
        .output()
        .expect("run fish");

    assert!(
        output.status.success(),
        "fish failed: stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let wt21 = wt_parent.path().join("pr-21");
    let wt21_canon = wt21.canonicalize().unwrap_or_else(|_| wt21.clone());
    assert!(
        stdout.contains(&format!("AFTER_21_CD:  {}", wt21.display()))
            || stdout.contains(&format!("AFTER_21_CD:  {}", wt21_canon.display())),
        "expected fish pr checkout 21 --cd to enter {}, got:\n{}",
        wt21.display(),
        stdout
    );
}
