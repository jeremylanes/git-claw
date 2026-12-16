//! Integration tests for PR lifecycle workflows (`create`, `status`, `open`, `sync`, `merge`)
//! using a deterministic mock `PrProvider` against real temporary Git repositories and bare remotes.

use git_claw::core::branch::BranchType;
use git_claw::infra::error::PrError;
use git_claw::infra::pr::{
    ChecksState, CreatePrRequest, MergePrRequest, MergeStrategy, MergeableState, PrInfo,
    PrProvider, PrState, PrStatus, ReviewDecision,
};
use git_claw::workflow::pr::{
    pr_create_with_provider, pr_merge_with_provider, pr_open_with_provider,
    pr_status_with_provider, pr_sync_with_provider, PrCreateOptions, PrMergeOptions, PrOpenOptions,
    PrStatusOptions, PrSyncOptions,
};
use git_claw::workflow::{start_worktree, StartOptions, WorkflowError};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use tempfile::tempdir;

static TARGET_CD_MUTEX: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct CreatedPrCall {
    repo_root: PathBuf,
    branch: String,
    base: String,
    title: Option<String>,
    body: Option<String>,
    draft: bool,
}

#[derive(Debug, Default)]
struct MockPrProvider {
    statuses: Mutex<BTreeMap<String, PrStatus>>,
    created: Mutex<Vec<CreatedPrCall>>,
    merged: Mutex<Vec<(String, MergeStrategy)>>,
    merged_numbers: Mutex<Vec<(u64, MergeStrategy, bool)>>,
    opened: Mutex<Vec<String>>,
    opened_numbers: Mutex<Vec<u64>>,
    approved: Mutex<Vec<(u64, Option<String>)>>,
    next_number: Mutex<u64>,
}

impl MockPrProvider {
    fn new() -> Self {
        Self {
            statuses: Mutex::new(BTreeMap::new()),
            created: Mutex::new(Vec::new()),
            merged: Mutex::new(Vec::new()),
            merged_numbers: Mutex::new(Vec::new()),
            opened: Mutex::new(Vec::new()),
            opened_numbers: Mutex::new(Vec::new()),
            approved: Mutex::new(Vec::new()),
            next_number: Mutex::new(100),
        }
    }

    fn insert_status(&self, status: PrStatus) {
        self.statuses
            .lock()
            .unwrap()
            .insert(status.branch.clone(), status);
    }

    fn created_calls(&self) -> Vec<CreatedPrCall> {
        self.created.lock().unwrap().clone()
    }

    fn opened_calls(&self) -> Vec<String> {
        self.opened.lock().unwrap().clone()
    }

    #[allow(dead_code)]
    fn opened_number_calls(&self) -> Vec<u64> {
        self.opened_numbers.lock().unwrap().clone()
    }

    fn merged_calls(&self) -> Vec<(String, MergeStrategy)> {
        self.merged.lock().unwrap().clone()
    }

    #[allow(dead_code)]
    fn merged_number_calls(&self) -> Vec<(u64, MergeStrategy, bool)> {
        self.merged_numbers.lock().unwrap().clone()
    }

    #[allow(dead_code)]
    fn approved_calls(&self) -> Vec<(u64, Option<String>)> {
        self.approved.lock().unwrap().clone()
    }
}

impl PrProvider for MockPrProvider {
    fn create_pr(&self, req: &CreatePrRequest<'_>) -> Result<PrInfo, PrError> {
        let mut num_guard = self.next_number.lock().unwrap();
        *num_guard += 1;
        let number = *num_guard;
        drop(num_guard);

        self.created.lock().unwrap().push(CreatedPrCall {
            repo_root: req.repo_root.to_path_buf(),
            branch: req.branch.to_string(),
            base: req.base.to_string(),
            title: req.title.map(|s| s.to_string()),
            body: req.body.map(|s| s.to_string()),
            draft: req.draft,
        });

        let state = if req.draft {
            PrState::Draft
        } else {
            PrState::Open
        };
        let url = format!("https://github.com/acme/demo/pull/{}", number);
        let head_sha = git_claw::infra::git::git_head_oid(req.repo_root).unwrap_or_default();

        self.statuses.lock().unwrap().insert(
            req.branch.to_string(),
            PrStatus {
                number,
                url: url.clone(),
                title: req.title.unwrap_or("").to_string(),
                author: "tester".to_string(),
                branch: req.branch.to_string(),
                base: req.base.to_string(),
                state,
                review_decision: ReviewDecision::ReviewRequired,
                checks_state: ChecksState::Passing,
                mergeable: MergeableState::Mergeable,
                head_sha,
            },
        );

        Ok(PrInfo {
            number,
            url,
            branch: req.branch.to_string(),
            base: req.base.to_string(),
            state,
            draft: req.draft,
        })
    }

    fn get_pr_status(&self, _repo_root: &Path, branch: &str) -> Result<Option<PrStatus>, PrError> {
        Ok(self.statuses.lock().unwrap().get(branch).cloned())
    }

    fn merge_pr(&self, req: &MergePrRequest<'_>) -> Result<(), PrError> {
        self.merged
            .lock()
            .unwrap()
            .push((req.branch.to_string(), req.strategy));
        if let Some(status) = self.statuses.lock().unwrap().get_mut(req.branch) {
            status.state = PrState::Merged;
        }
        Ok(())
    }

    fn open_pr(&self, _repo_root: &Path, branch: &str) -> Result<(), PrError> {
        self.opened.lock().unwrap().push(branch.to_string());
        Ok(())
    }

    fn list_prs(
        &self,
        _repo_root: &Path,
        filter: &git_claw::infra::pr::PrListFilter<'_>,
    ) -> Result<Vec<PrStatus>, PrError> {
        let mut items: Vec<PrStatus> = self
            .statuses
            .lock()
            .unwrap()
            .values()
            .filter(|st| match filter.state.to_ascii_lowercase().as_str() {
                "open" => matches!(st.state, PrState::Open | PrState::Draft),
                "merged" => st.state == PrState::Merged,
                "closed" => st.state == PrState::Closed,
                _ => true,
            })
            .cloned()
            .collect();
        items.sort_by_key(|s| s.number);
        items.truncate(filter.limit as usize);
        Ok(items)
    }

    fn get_pr_by_number(&self, _repo_root: &Path, number: u64) -> Result<PrStatus, PrError> {
        self.statuses
            .lock()
            .unwrap()
            .values()
            .find(|st| st.number == number)
            .cloned()
            .ok_or_else(|| PrError::CommandFailed {
                command: format!("mock pr view {}", number),
                message: format!("PR #{} not found", number),
            })
    }

    fn approve_pr(
        &self,
        _repo_root: &Path,
        number: u64,
        comment: Option<&str>,
    ) -> Result<(), PrError> {
        self.approved
            .lock()
            .unwrap()
            .push((number, comment.map(|s| s.to_string())));
        for st in self.statuses.lock().unwrap().values_mut() {
            if st.number == number {
                st.review_decision = ReviewDecision::Approved;
            }
        }
        Ok(())
    }

    fn open_pr_by_number(&self, _repo_root: &Path, number: u64) -> Result<(), PrError> {
        self.opened_numbers.lock().unwrap().push(number);
        Ok(())
    }

    fn merge_pr_by_number(
        &self,
        _repo_root: &Path,
        number: u64,
        strategy: MergeStrategy,
        delete_remote: bool,
    ) -> Result<PrInfo, PrError> {
        self.merged_numbers
            .lock()
            .unwrap()
            .push((number, strategy, delete_remote));
        let mut guard = self.statuses.lock().unwrap();
        let st = guard
            .values_mut()
            .find(|s| s.number == number)
            .ok_or_else(|| PrError::CommandFailed {
                command: format!("mock pr merge {}", number),
                message: format!("PR #{} not found", number),
            })?;
        st.state = PrState::Merged;
        Ok(PrInfo {
            number: st.number,
            url: st.url.clone(),
            branch: st.branch.clone(),
            base: st.base.clone(),
            state: PrState::Merged,
            draft: false,
        })
    }
}

fn setup_repo_with_remote(
    extra_toml: &str,
) -> (tempfile::TempDir, tempfile::TempDir, tempfile::TempDir) {
    let remote_dir = tempdir().expect("remote dir");
    let repo_dir = tempdir().expect("repo dir");
    let wt_parent = tempdir().expect("wt parent dir");

    let init_remote = Command::new("git")
        .args(["init", "--bare", "-b", "main"])
        .current_dir(remote_dir.path())
        .output()
        .expect("git init bare");
    assert!(init_remote.status.success());

    let repo_path = repo_dir.path();
    let init = Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(repo_path)
        .output()
        .expect("git init");
    assert!(init.status.success());

    let _ = Command::new("git")
        .args(["config", "user.name", "Tester"])
        .current_dir(repo_path)
        .output();
    let _ = Command::new("git")
        .args(["config", "user.email", "tester@test.local"])
        .current_dir(repo_path)
        .output();

    let add_remote = Command::new("git")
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

    fs::write(repo_path.join("README.md"), "# PR Workflow Test\n").expect("write readme");
    let config = format!(
        "[project]\nmain_branch = \"main\"\nworktree_root = \"{}\"\n\n{}\n",
        wt_parent.path().display(),
        extra_toml
    );
    fs::write(repo_path.join(".git-claw.toml"), config).expect("write config");

    let add = Command::new("git")
        .args(["add", "."])
        .current_dir(repo_path)
        .output()
        .expect("git add");
    assert!(add.status.success());

    let commit = Command::new("git")
        .args(["commit", "-m", "Initial commit"])
        .current_dir(repo_path)
        .output()
        .expect("git commit");
    assert!(commit.status.success());

    let push = Command::new("git")
        .args(["push", "-u", "origin", "main"])
        .current_dir(repo_path)
        .output()
        .expect("git push main");
    assert!(push.status.success());

    (remote_dir, repo_dir, wt_parent)
}

fn commit_in_dir(dir: &Path, filename: &str, content: &str, msg: &str) {
    fs::write(dir.join(filename), content).expect("write file");
    let add = Command::new("git")
        .args(["add", filename])
        .current_dir(dir)
        .output()
        .expect("git add");
    assert!(add.status.success());
    let commit = Command::new("git")
        .args(["commit", "-m", msg])
        .current_dir(dir)
        .output()
        .expect("git commit");
    assert!(commit.status.success());
}

#[test]
fn test_pr_create_pushes_branch_and_is_idempotent() {
    let (_remote, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "oauth",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start oauth");

    let wt_path = wt_parent.path().join("oauth");
    commit_in_dir(&wt_path, "oauth.rs", "// oauth\n", "feat: add oauth");

    let provider = MockPrProvider::new();

    // First call creates PR and auto-pushes branch to origin
    let first = pr_create_with_provider(
        PrCreateOptions {
            name: None,
            title: Some("Add OAuth"),
            body: Some("Implements OAuth2"),
            draft: true,
            base: None,
            remote: None,
            web: false,
            force: false,
            repo_root: Some(&wt_path),
        },
        &provider,
        true,
    )
    .expect("pr create");

    assert_eq!(first.number, 101);
    assert_eq!(first.branch, "feature/oauth");
    assert_eq!(first.base, "main");
    assert_eq!(first.state, "DRAFT");
    assert!(first.draft);
    assert!(!first.already_existed);
    assert_eq!(provider.created_calls().len(), 1);
    assert_eq!(
        provider.created_calls()[0]
            .repo_root
            .canonicalize()
            .unwrap(),
        wt_path.canonicalize().unwrap(),
        "provider.create_pr must execute inside the worktree directory so --fill reads branch commits"
    );
    assert!(
        git_claw::infra::git::git_remote_branch_exists(repo_path, "origin", "feature/oauth")
            .unwrap()
    );

    // Second call is idempotent: returns existing PR without calling create_pr again
    let second = pr_create_with_provider(
        PrCreateOptions {
            name: Some("oauth"),
            title: None,
            body: None,
            draft: false,
            base: None,
            remote: None,
            web: true,
            force: false,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("idempotent pr create");

    assert_eq!(second.number, 101);
    assert!(second.already_existed);
    assert_eq!(provider.created_calls().len(), 1);
    assert_eq!(provider.opened_calls(), vec!["feature/oauth".to_string()]);

    let json = serde_json::to_value(&second).expect("serializes json");
    assert_eq!(json["number"], 101);
    assert_eq!(json["already_existed"], true);
}

#[test]
fn test_pr_create_rejects_spike_branch() {
    let (_remote, repo_dir, _wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Spike,
        name: "poc-cache",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start spike");

    let provider = MockPrProvider::new();
    let res = pr_create_with_provider(
        PrCreateOptions {
            name: Some("poc-cache"),
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    );

    assert!(res.is_err());
    let msg = res.unwrap_err().to_string().to_ascii_lowercase();
    assert!(
        msg.contains("spike"),
        "expected spike rejection message, got: {}",
        msg
    );
    assert!(provider.created_calls().is_empty());
}

#[test]
fn test_pr_create_pre_pr_hook_blocks_unless_force() {
    let (_remote, repo_dir, wt_parent) = setup_repo_with_remote("[hooks]\npre_pr = \"exit 1\"\n");
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "linted",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start linted");

    let wt_path = wt_parent.path().join("linted");
    commit_in_dir(&wt_path, "a.txt", "a\n", "feat: a");

    let provider = MockPrProvider::new();
    let blocked = pr_create_with_provider(
        PrCreateOptions {
            name: Some("linted"),
            force: false,
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    );
    assert!(matches!(
        blocked,
        Err(WorkflowError::Hook(
            git_claw::infra::error::HookError::PrePrBlocked { .. }
        ))
    ));
    assert!(provider.created_calls().is_empty());

    let forced = pr_create_with_provider(
        PrCreateOptions {
            name: Some("linted"),
            force: true,
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("forced pr create succeeds");
    assert_eq!(forced.branch, "feature/linted");
    assert_eq!(provider.created_calls().len(), 1);
}

#[test]
fn test_pr_status_single_and_all_skips_spikes() {
    let (_remote, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "alpha",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start alpha");
    start_worktree(StartOptions {
        branch_type: BranchType::Bugfix,
        name: "beta",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start beta");
    start_worktree(StartOptions {
        branch_type: BranchType::Spike,
        name: "gamma",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start spike gamma");

    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 55,
        url: "https://github.com/acme/demo/pull/55".to_string(),
        title: "Alpha feature".to_string(),
        author: "alice".to_string(),
        branch: "feature/alpha".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Mergeable,
        head_sha: "deadbeef".to_string(),
    });

    // Single mode from inside alpha worktree
    let alpha_wt = wt_parent.path().join("alpha");
    let single = pr_status_with_provider(
        PrStatusOptions {
            name: None,
            all: false,
            remote: None,
            repo_root: Some(&alpha_wt),
        },
        &provider,
        true,
    )
    .expect("single status");
    assert_eq!(single.pull_requests.len(), 1);
    assert_eq!(single.pull_requests[0].number, Some(55));
    assert_eq!(single.pull_requests[0].state, "OPEN");
    assert_eq!(single.pull_requests[0].review_decision, "APPROVED");

    // Root mode (no name, cwd at primary repo root) returns all non-spike worktrees
    let all_from_root = pr_status_with_provider(
        PrStatusOptions {
            name: None,
            all: false,
            remote: None,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("root status");
    assert_eq!(all_from_root.pull_requests.len(), 2);
    assert!(all_from_root
        .pull_requests
        .iter()
        .all(|item| item.name != "gamma"));

    let beta_item = all_from_root
        .pull_requests
        .iter()
        .find(|i| i.name == "beta")
        .expect("beta item");
    assert_eq!(beta_item.state, "NONE");
    assert_eq!(beta_item.number, None);

    let json = serde_json::to_value(&all_from_root).expect("serializes status json");
    assert_eq!(json["pull_requests"].as_array().unwrap().len(), 2);
}

#[test]
fn test_pr_open_delegates_to_provider() {
    let (_remote, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "docs-fix",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start docs-fix");

    let wt_path = wt_parent.path().join("docs-fix");
    let provider = MockPrProvider::new();
    pr_open_with_provider(
        PrOpenOptions {
            name: None,
            remote: None,
            repo_root: Some(&wt_path),
        },
        &provider,
    )
    .expect("pr open");

    assert_eq!(
        provider.opened_calls(),
        vec!["feature/docs-fix".to_string()]
    );
}

/// Simulates a GitHub/GitLab squash-merge onto `origin/main` in a separate temporary clone
/// (no Git merge-parent ancestry with the feature branch, and optionally deletes remote branch).
fn simulate_remote_squash_merge(
    bare_remote: &Path,
    filename: &str,
    content: &str,
    delete_remote_branch: Option<&str>,
) -> String {
    let clone_dir = tempdir().expect("clone dir");
    let clone = Command::new("git")
        .args([
            "clone",
            &bare_remote.to_string_lossy(),
            &clone_dir.path().to_string_lossy(),
        ])
        .output()
        .expect("clone bare");
    assert!(clone.status.success());

    let _ = Command::new("git")
        .args(["config", "user.name", "Forge Bot"])
        .current_dir(clone_dir.path())
        .output();
    let _ = Command::new("git")
        .args(["config", "user.email", "bot@forge.local"])
        .current_dir(clone_dir.path())
        .output();

    commit_in_dir(
        clone_dir.path(),
        filename,
        content,
        "feat: squash merged PR (#101)",
    );

    let push = Command::new("git")
        .args(["push", "origin", "main"])
        .current_dir(clone_dir.path())
        .output()
        .expect("push squash main");
    assert!(push.status.success());

    if let Some(branch) = delete_remote_branch {
        let _ = Command::new("git")
            .args(["push", "origin", "--delete", branch])
            .current_dir(clone_dir.path())
            .output();
    }

    git_claw::infra::git::git_head_oid(clone_dir.path()).expect("remote main oid")
}

#[test]
fn test_pr_sync_merged_squash_cleans_worktree_runs_hook_and_pulls_main() {
    let _cd_guard = TARGET_CD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let hook_marker = tempdir().expect("marker dir");
    let marker_file = hook_marker.path().join("post_finish.log");
    let extra_toml = format!(
        "[hooks]\npost_finish = \"echo $CLAW_WORKTREE_NAME:$CLAW_SLOT_ID > '{}'\"\n",
        marker_file.display()
    );
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote(&extra_toml);
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "squash-me",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start squash-me");

    let wt_path = wt_parent.path().join("squash-me");
    commit_in_dir(&wt_path, "feature.rs", "// feature\n", "feat: add feature");
    git_claw::infra::git::git_push_upstream(&wt_path, "origin", "feature/squash-me")
        .expect("push feature");
    let wt_head = git_claw::infra::git::git_head_oid(&wt_path).expect("wt head");

    // Simulate squash-merge on remote (local branch is NOT an ancestor of origin/main!)
    let expected_main_oid =
        simulate_remote_squash_merge(remote_dir.path(), "feature.rs", "// feature\n", None);

    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 201,
        url: "https://github.com/acme/demo/pull/201".to_string(),
        title: "Squash me".to_string(),
        author: "alice".to_string(),
        branch: "feature/squash-me".to_string(),
        base: "main".to_string(),
        state: PrState::Merged,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Unknown,
        head_sha: wt_head,
    });

    let summary = pr_sync_with_provider(
        PrSyncOptions {
            name: None,
            all: false,
            remote: None,
            keep_remote: false,
            force: false,
            repo_root: Some(&wt_path),
        },
        &provider,
        true,
    )
    .expect("pr sync succeeds");

    assert_eq!(summary.synced.len(), 1);
    assert!(summary.skipped.is_empty());
    assert_eq!(summary.synced[0].name, "squash-me");
    assert_eq!(summary.synced[0].number, 201);
    assert!(summary.synced[0].remote_deleted);
    assert!(summary.main_pulled);

    // Worktree removed, local branch deleted, remote branch deleted, slot released
    assert!(!wt_path.exists());
    assert!(!git_claw::infra::git::git_branch_exists(repo_path, "feature/squash-me").unwrap());
    assert!(!git_claw::infra::git::git_remote_branch_exists(
        repo_path,
        "origin",
        "feature/squash-me"
    )
    .unwrap());

    // Main fast-forwarded to squash-merge commit
    let main_oid = git_claw::infra::git::git_head_oid(repo_path).expect("main oid");
    assert_eq!(main_oid, expected_main_oid);

    // post_finish hook ran with slot metadata
    let marker = fs::read_to_string(&marker_file).expect("post_finish marker exists");
    assert_eq!(marker.trim(), "squash-me:1");

    // Target cd hint written for shell-hook auto-cd
    let target_cd = fs::read_to_string("/tmp/.git_claw_target_cd").expect("target cd hint");
    assert_eq!(
        Path::new(target_cd.trim()).canonicalize().unwrap(),
        repo_path.canonicalize().unwrap()
    );

    // JSON serialization check
    let json = serde_json::to_value(&summary).expect("serializes sync json");
    assert_eq!(json["synced"][0]["number"], 201);
    assert_eq!(json["main_pulled"], true);
}

#[test]
fn test_pr_sync_dirty_and_post_merge_commit_guards_with_force_override() {
    let _cd_guard = TARGET_CD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "guarded",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start guarded");

    let wt_path = wt_parent.path().join("guarded");
    commit_in_dir(&wt_path, "base.rs", "// base\n", "feat: base");
    git_claw::infra::git::git_push_upstream(&wt_path, "origin", "feature/guarded").expect("push");
    let merged_sha = git_claw::infra::git::git_head_oid(&wt_path).expect("merged sha");

    simulate_remote_squash_merge(
        remote_dir.path(),
        "base.rs",
        "// base\n",
        Some("feature/guarded"),
    );

    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 202,
        url: "https://github.com/acme/demo/pull/202".to_string(),
        title: "Guarded".to_string(),
        author: "alice".to_string(),
        branch: "feature/guarded".to_string(),
        base: "main".to_string(),
        state: PrState::Merged,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Unknown,
        head_sha: merged_sha,
    });

    // Guard 1: uncommitted file blocks sync without --force
    fs::write(wt_path.join("uncommitted.txt"), "wip\n").expect("write dirty");
    let dirty_err = pr_sync_with_provider(
        PrSyncOptions {
            name: Some("guarded"),
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    );
    assert!(dirty_err.is_err());
    assert!(wt_path.exists());

    // Remove dirty file, then add an extra local commit after merged_sha (Guard 2)
    fs::remove_file(wt_path.join("uncommitted.txt")).expect("remove dirty");
    commit_in_dir(&wt_path, "post_merge.rs", "// extra\n", "feat: after merge");

    let post_commit_err = pr_sync_with_provider(
        PrSyncOptions {
            name: Some("guarded"),
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    );
    assert!(post_commit_err.is_err());
    assert!(wt_path.exists());

    // With --force, sync proceeds and handles already-deleted remote branch gracefully
    let forced = pr_sync_with_provider(
        PrSyncOptions {
            name: Some("guarded"),
            force: true,
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("forced sync succeeds");
    assert_eq!(forced.synced.len(), 1);
    assert!(!forced.synced[0].remote_deleted);
    assert!(!wt_path.exists());
}

#[test]
fn test_pr_sync_all_batch_and_skips_unmerged_or_closed() {
    let _cd_guard = TARGET_CD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    for (bt, name) in [
        (BranchType::Feature, "merged-one"),
        (BranchType::Feature, "open-one"),
        (BranchType::Bugfix, "closed-one"),
        (BranchType::Feature, "no-pr"),
        (BranchType::Spike, "spike-ignored"),
    ] {
        start_worktree(StartOptions {
            branch_type: bt,
            name,
            isolated: false,
            repo_root: Some(repo_path),
        })
        .expect("start worktree");
    }

    let merged_wt = wt_parent.path().join("merged-one");
    commit_in_dir(&merged_wt, "m1.rs", "// m1\n", "feat: m1");
    git_claw::infra::git::git_push_upstream(&merged_wt, "origin", "feature/merged-one")
        .expect("push merged-one");
    let merged_sha = git_claw::infra::git::git_head_oid(&merged_wt).expect("merged sha");
    simulate_remote_squash_merge(remote_dir.path(), "m1.rs", "// m1\n", None);

    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 301,
        url: "https://github.com/acme/demo/pull/301".to_string(),
        title: "Merged one".to_string(),
        author: "alice".to_string(),
        branch: "feature/merged-one".to_string(),
        base: "main".to_string(),
        state: PrState::Merged,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Unknown,
        head_sha: merged_sha,
    });
    provider.insert_status(PrStatus {
        number: 302,
        url: "https://github.com/acme/demo/pull/302".to_string(),
        title: "Open one".to_string(),
        author: "bob".to_string(),
        branch: "feature/open-one".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::ReviewRequired,
        checks_state: ChecksState::Pending,
        mergeable: MergeableState::Mergeable,
        head_sha: "abc".to_string(),
    });
    provider.insert_status(PrStatus {
        number: 303,
        url: "https://github.com/acme/demo/pull/303".to_string(),
        title: "Closed one".to_string(),
        author: "carol".to_string(),
        branch: "bugfix/closed-one".to_string(),
        base: "main".to_string(),
        state: PrState::Closed,
        review_decision: ReviewDecision::None,
        checks_state: ChecksState::None,
        mergeable: MergeableState::Unknown,
        head_sha: "def".to_string(),
    });

    let summary = pr_sync_with_provider(
        PrSyncOptions {
            name: None,
            all: true,
            remote: None,
            keep_remote: true,
            force: false,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("pr sync --all");

    assert_eq!(summary.synced.len(), 1);
    assert_eq!(summary.synced[0].name, "merged-one");
    assert!(!summary.synced[0].remote_deleted); // keep_remote = true
    assert!(summary.main_pulled);

    // Remote branch kept because keep_remote = true
    assert!(git_claw::infra::git::git_remote_branch_exists(
        repo_path,
        "origin",
        "feature/merged-one"
    )
    .unwrap());

    // 3 non-spike unmerged worktrees skipped; spike untouched and not listed
    assert_eq!(summary.skipped.len(), 3);
    assert!(!merged_wt.exists());
    assert!(wt_parent.path().join("open-one").exists());
    assert!(wt_parent.path().join("closed-one").exists());
    assert!(wt_parent.path().join("no-pr").exists());
    assert!(wt_parent.path().join("spike-ignored").exists());
}

#[test]
fn test_pr_sync_dirty_main_warns_without_failing_cleanup() {
    let _cd_guard = TARGET_CD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "clean-wt",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start clean-wt");

    let wt_path = wt_parent.path().join("clean-wt");
    commit_in_dir(&wt_path, "c.rs", "// c\n", "feat: c");
    let wt_sha = git_claw::infra::git::git_head_oid(&wt_path).expect("wt sha");
    simulate_remote_squash_merge(remote_dir.path(), "c.rs", "// c\n", None);

    // Dirty primary repo main working tree
    fs::write(repo_path.join("local_notes.txt"), "dirty main\n").expect("dirty main");

    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 401,
        url: "https://github.com/acme/demo/pull/401".to_string(),
        title: "Clean wt".to_string(),
        author: "alice".to_string(),
        branch: "feature/clean-wt".to_string(),
        base: "main".to_string(),
        state: PrState::Merged,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Unknown,
        head_sha: wt_sha,
    });

    let summary = pr_sync_with_provider(
        PrSyncOptions {
            name: Some("clean-wt"),
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("sync succeeds even when main is dirty");

    assert_eq!(summary.synced.len(), 1);
    assert!(!summary.main_pulled);
    assert!(!wt_path.exists());
}

#[test]
fn test_pr_merge_merges_and_cleans_up_atomically() {
    let _cd_guard = TARGET_CD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "ship-it",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start ship-it");

    let wt_path = wt_parent.path().join("ship-it");
    commit_in_dir(&wt_path, "ship.rs", "// ship\n", "feat: ship");
    git_claw::infra::git::git_push_upstream(&wt_path, "origin", "feature/ship-it").expect("push");
    let wt_sha = git_claw::infra::git::git_head_oid(&wt_path).expect("wt sha");

    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 501,
        url: "https://github.com/acme/demo/pull/501".to_string(),
        title: "Ship it".to_string(),
        author: "alice".to_string(),
        branch: "feature/ship-it".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Mergeable,
        head_sha: wt_sha,
    });

    // Dirty worktree rejected before merge unless --force
    fs::write(wt_path.join("scratch.txt"), "uncommitted\n").expect("write dirty");
    let dirty_res = pr_merge_with_provider(
        PrMergeOptions {
            name: None,
            strategy: MergeStrategy::Squash,
            remote: None,
            keep_remote: false,
            force: false,
            repo_root: Some(&wt_path),
        },
        &provider,
        true,
    );
    assert!(dirty_res.is_err());
    assert!(provider.merged_calls().is_empty());

    fs::remove_file(wt_path.join("scratch.txt")).expect("clean dirty");

    // Simulate remote main receiving the merged commit so main_pulled = true
    let expected_oid =
        simulate_remote_squash_merge(remote_dir.path(), "ship.rs", "// ship\n", None);

    let summary = pr_merge_with_provider(
        PrMergeOptions {
            name: None,
            strategy: MergeStrategy::Squash,
            remote: None,
            keep_remote: false,
            force: false,
            repo_root: Some(&wt_path),
        },
        &provider,
        true,
    )
    .expect("pr merge succeeds");

    assert_eq!(summary.number, 501);
    assert_eq!(summary.name, "ship-it");
    assert_eq!(summary.branch, "feature/ship-it");
    assert_eq!(summary.target_branch, "main");
    assert!(summary.remote_deleted);
    assert!(summary.main_pulled);
    assert_eq!(
        provider.merged_calls(),
        vec![("feature/ship-it".to_string(), MergeStrategy::Squash)]
    );
    assert!(!wt_path.exists());
    assert!(!git_claw::infra::git::git_branch_exists(repo_path, "feature/ship-it").unwrap());
    assert_eq!(
        git_claw::infra::git::git_head_oid(repo_path).unwrap(),
        expected_oid
    );

    let json = serde_json::to_value(&summary).expect("serializes merge json");
    assert_eq!(json["number"], 501);
    assert_eq!(json["remote_deleted"], true);
}

#[test]
fn test_pr_merge_rejects_spike_and_sync_all_skips_dirty_merged() {
    let _cd_guard = TARGET_CD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Spike,
        name: "throwaway",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start spike");

    let provider = MockPrProvider::new();
    let spike_err = pr_merge_with_provider(
        PrMergeOptions {
            name: Some("throwaway"),
            strategy: MergeStrategy::Merge,
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    );
    assert!(spike_err.is_err());
    assert!(spike_err
        .unwrap_err()
        .to_string()
        .to_ascii_lowercase()
        .contains("spike"));

    // Create two merged worktrees: one clean, one dirty
    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "clean-merged",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start clean-merged");
    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "dirty-merged",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start dirty-merged");

    let clean_wt = wt_parent.path().join("clean-merged");
    let dirty_wt = wt_parent.path().join("dirty-merged");
    commit_in_dir(&clean_wt, "clean.rs", "// clean\n", "feat: clean");
    commit_in_dir(&dirty_wt, "dirty.rs", "// dirty\n", "feat: dirty");
    fs::write(dirty_wt.join("wip.txt"), "uncommitted\n").expect("dirty file");

    let clean_sha = git_claw::infra::git::git_head_oid(&clean_wt).unwrap();
    let dirty_sha = git_claw::infra::git::git_head_oid(&dirty_wt).unwrap();
    simulate_remote_squash_merge(remote_dir.path(), "clean.rs", "// clean\n", None);

    provider.insert_status(PrStatus {
        number: 601,
        url: "https://github.com/acme/demo/pull/601".to_string(),
        title: "Clean merged".to_string(),
        author: "alice".to_string(),
        branch: "feature/clean-merged".to_string(),
        base: "main".to_string(),
        state: PrState::Merged,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Unknown,
        head_sha: clean_sha,
    });
    provider.insert_status(PrStatus {
        number: 602,
        url: "https://github.com/acme/demo/pull/602".to_string(),
        title: "Dirty merged".to_string(),
        author: "bob".to_string(),
        branch: "feature/dirty-merged".to_string(),
        base: "main".to_string(),
        state: PrState::Merged,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Unknown,
        head_sha: dirty_sha,
    });

    let summary = pr_sync_with_provider(
        PrSyncOptions {
            all: true,
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("batch sync succeeds while skipping dirty merged worktree");

    assert_eq!(summary.synced.len(), 1);
    assert_eq!(summary.synced[0].name, "clean-merged");
    assert_eq!(summary.skipped.len(), 1);
    assert_eq!(summary.skipped[0].name, "dirty-merged");
    assert_eq!(summary.skipped[0].state, "MERGED");
    assert!(!clean_wt.exists());
    assert!(dirty_wt.exists());
}

#[test]
fn test_cli_pr_json_commands_emit_single_valid_json_document() {
    let _cd_guard = TARGET_CD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();
    // Overwrite config cleanly so there is only one [project] section
    let config = format!(
        "[project]\nmain_branch = \"main\"\nworktree_root = \"{}\"\npr_provider = \"github\"\n\n[hooks]\npre_pr = \"echo pre-pr-banner\"\npost_finish = \"echo post-finish-banner\"\n",
        wt_parent.path().display()
    );
    fs::write(repo_path.join(".git-claw.toml"), config).expect("write config");
    let _ = Command::new("git")
        .args(["add", ".git-claw.toml"])
        .current_dir(repo_path)
        .output();
    let _ = Command::new("git")
        .args(["commit", "-m", "chore: configure pr provider"])
        .current_dir(repo_path)
        .output();
    let _ = Command::new("git")
        .args(["push", "origin", "main"])
        .current_dir(repo_path)
        .output();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "json-pr",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start json-pr");
    let wt_path = wt_parent.path().join("json-pr");
    commit_in_dir(&wt_path, "j.rs", "// json\n", "feat: json pr");

    let fake_bin = tempdir().expect("fake bin");
    let state_file = fake_bin.path().join("pr_state.txt");
    let mock_gh = fake_bin.path().join("gh");
    let script = format!(
        r#"#!/bin/sh
STATE_FILE="{}"
if [ "$1" = "pr" ] && [ "$2" = "create" ]; then
    echo "OPEN" > "$STATE_FILE"
    echo "https://github.com/acme/demo/pull/77"
    exit 0
fi
if [ "$1" = "pr" ] && [ "$2" = "view" ]; then
    if [ ! -f "$STATE_FILE" ]; then
        echo "no pull requests found for branch" >&2
        exit 1
    fi
    st="$(cat "$STATE_FILE")"
    printf '{{"number":77,"url":"https://github.com/acme/demo/pull/77","headRefName":"feature/json-pr","baseRefName":"main","state":"%s","isDraft":false,"reviewDecision":"APPROVED","mergeable":"MERGEABLE","headRefOid":"","statusCheckRollup":[]}}\n' "$st"
    exit 0
fi
if [ "$1" = "pr" ] && [ "$2" = "list" ]; then
    echo "[]"
    exit 0
fi
if [ "$1" = "pr" ] && [ "$2" = "merge" ]; then
    echo "MERGED" > "$STATE_FILE"
    exit 0
fi
exit 1
"#,
        state_file.display()
    );
    fs::write(&mock_gh, script).expect("write mock gh");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&mock_gh, fs::Permissions::from_mode(0o755)).expect("chmod mock gh");
    }

    let path_env = format!(
        "{}:{}",
        fake_bin.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );

    // 1. pr create --json
    let create_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("bin")
        .current_dir(&wt_path)
        .env("PATH", &path_env)
        .args(["pr", "create", "--title", "JSON PR", "--json"])
        .output()
        .expect("run pr create");
    assert!(
        create_out.status.success(),
        "pr create failed: {}",
        String::from_utf8_lossy(&create_out.stderr)
    );
    let create_json: serde_json::Value =
        serde_json::from_slice(&create_out.stdout).expect("valid create json");
    assert_eq!(create_json["number"], 77);
    assert_eq!(create_json["already_existed"], false);

    // 2. pr status --all --json
    let status_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("bin")
        .current_dir(repo_path)
        .env("PATH", &path_env)
        .args(["pr", "status", "--all", "--json"])
        .output()
        .expect("run pr status");
    assert!(status_out.status.success());
    let status_json: serde_json::Value =
        serde_json::from_slice(&status_out.stdout).expect("valid status json");
    assert_eq!(status_json["pull_requests"][0]["number"], 77);
    assert_eq!(status_json["pull_requests"][0]["state"], "OPEN");

    // 3. pr merge --squash --json
    let _ = simulate_remote_squash_merge(remote_dir.path(), "j.rs", "// json\n", None);
    let merge_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("bin")
        .current_dir(&wt_path)
        .env("PATH", &path_env)
        .args(["pr", "merge", "--squash", "--json"])
        .output()
        .expect("run pr merge");
    assert!(
        merge_out.status.success(),
        "pr merge failed: {}",
        String::from_utf8_lossy(&merge_out.stderr)
    );
    let merge_json: serde_json::Value =
        serde_json::from_slice(&merge_out.stdout).expect("valid merge json");
    assert_eq!(merge_json["number"], 77);
    assert_eq!(merge_json["main_pulled"], true);
    assert!(!wt_path.exists());

    // 4. pr sync --json with noisy post_finish hook must also emit a single pure JSON document
    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "json-sync",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start json-sync");
    let sync_wt = wt_parent.path().join("json-sync");
    commit_in_dir(&sync_wt, "s.rs", "// sync\n", "feat: json sync");
    let sync_sha = git_claw::infra::git::git_head_oid(&sync_wt).expect("sync sha");
    let _ = simulate_remote_squash_merge(remote_dir.path(), "s.rs", "// sync\n", None);

    let sync_mock_gh = fake_bin.path().join("gh");
    let sync_script = format!(
        r#"#!/bin/sh
if [ "$1" = "pr" ] && [ "$2" = "view" ]; then
    printf '{{"number":78,"url":"https://github.com/acme/demo/pull/78","headRefName":"feature/json-sync","baseRefName":"main","state":"MERGED","isDraft":false,"reviewDecision":"APPROVED","mergeable":"UNKNOWN","headRefOid":"{}","statusCheckRollup":[]}}\n'
    exit 0
fi
exit 1
"#,
        sync_sha
    );
    fs::write(&sync_mock_gh, sync_script).expect("write sync mock gh");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&sync_mock_gh, fs::Permissions::from_mode(0o755))
            .expect("chmod sync mock gh");
    }

    let sync_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("bin")
        .current_dir(&sync_wt)
        .env("PATH", &path_env)
        .args(["pr", "sync", "--json"])
        .output()
        .expect("run pr sync --json");
    assert!(
        sync_out.status.success(),
        "pr sync --json failed: {}",
        String::from_utf8_lossy(&sync_out.stderr)
    );
    let sync_json: serde_json::Value =
        serde_json::from_slice(&sync_out.stdout).expect("valid pure sync json");
    assert_eq!(sync_json["synced"][0]["name"], "json-sync");
    assert_eq!(sync_json["synced"][0]["number"], 78);
    assert_eq!(sync_json["main_pulled"], true);
    assert!(!sync_wt.exists());
}

#[test]
fn test_pr_sync_whitelists_claw_artifacts_and_blocks_nested_user_untracked() {
    let _cd_guard = TARGET_CD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let extra_toml = r#"
[files]
copy = ["config/local.env"]

[docker]
compose_file = "deploy/docker-compose.yml"
network = "app_net"
shared_services = ["postgres"]

[environment]
type = "pyenv"
name = "3.12.0"
copy_files = [".python-version"]

[cache]
strategy = "shared"
directories = ["node_modules"]
"#;
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote(extra_toml);
    let repo_path = repo_dir.path();

    // Commit tracked compose file so Docker override generates root + deploy/docker-compose.override.yml
    fs::create_dir_all(repo_path.join("deploy")).expect("create deploy dir");
    fs::write(
        repo_path.join("deploy/docker-compose.yml"),
        "services:\n  web:\n    image: alpine\n  postgres:\n    image: postgres\n",
    )
    .expect("write compose");
    commit_in_dir(
        repo_path,
        "deploy/docker-compose.yml",
        "services:\n  web:\n    image: alpine\n  postgres:\n    image: postgres\n",
        "chore: add compose",
    );
    let _ = Command::new("git")
        .args(["push", "origin", "main"])
        .current_dir(repo_path)
        .output();

    // Create untracked primary-repo artifacts that git-claw copies/propagates/symlinks into worktrees
    fs::create_dir_all(repo_path.join("config")).expect("create config dir");
    fs::write(repo_path.join("config/local.env"), "PORT_WEB=8000\n").expect("write local.env");
    fs::write(repo_path.join(".python-version"), "3.12.0\n").expect("write python version");
    fs::create_dir_all(repo_path.join("node_modules/pkg")).expect("create node_modules");

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "artifacts-wt",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start artifacts-wt");

    let wt_path = wt_parent.path().join("artifacts-wt");
    assert!(wt_path.join(".env.worktree").exists());
    assert!(wt_path.join("docker-compose.override.yml").exists());
    assert!(wt_path.join("deploy/docker-compose.override.yml").exists());
    assert!(wt_path.join("config/local.env").exists());
    assert!(wt_path.join(".python-version").exists());
    assert!(wt_path.join("node_modules").exists());

    commit_in_dir(&wt_path, "work.rs", "// done\n", "feat: work");
    let wt_sha = git_claw::infra::git::git_head_oid(&wt_path).expect("wt sha");
    simulate_remote_squash_merge(remote_dir.path(), "work.rs", "// done\n", None);

    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 801,
        url: "https://github.com/acme/demo/pull/801".to_string(),
        title: "Artifacts wt".to_string(),
        author: "alice".to_string(),
        branch: "feature/artifacts-wt".to_string(),
        base: "main".to_string(),
        state: PrState::Merged,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Unknown,
        head_sha: wt_sha,
    });

    // Adding a user-owned untracked file inside the SAME config/ subdir MUST still block sync (-uall!)
    fs::write(wt_path.join("config/user_new.txt"), "keep me\n").expect("write user nested file");
    let blocked = pr_sync_with_provider(
        PrSyncOptions {
            name: Some("artifacts-wt"),
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    );
    assert!(
        blocked.is_err(),
        "nested user untracked file config/user_new.txt must block pr sync"
    );
    assert!(wt_path.exists());

    // Removing the user file leaves ONLY git-claw generated artifacts -> sync MUST succeed without --force!
    fs::remove_file(wt_path.join("config/user_new.txt")).expect("remove user file");
    let synced = pr_sync_with_provider(
        PrSyncOptions {
            name: Some("artifacts-wt"),
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("git-claw generated artifacts must not trigger false dirty abort");
    assert_eq!(synced.synced.len(), 1);
    assert!(!wt_path.exists());
}

#[test]
fn test_pr_merge_blocks_unpushed_local_commits_unless_force() {
    let _cd_guard = TARGET_CD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "unpushed-merge",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start unpushed-merge");

    let wt_path = wt_parent.path().join("unpushed-merge");
    commit_in_dir(&wt_path, "pushed.rs", "// pushed\n", "feat: pushed");
    git_claw::infra::git::git_push_upstream(&wt_path, "origin", "feature/unpushed-merge")
        .expect("push");
    let pushed_sha = git_claw::infra::git::git_head_oid(&wt_path).expect("pushed sha");

    // Local commit created AFTER PR push (not pushed to remote!)
    commit_in_dir(&wt_path, "local_only.rs", "// unpushed\n", "feat: unpushed");

    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 802,
        url: "https://github.com/acme/demo/pull/802".to_string(),
        title: "Unpushed merge".to_string(),
        author: "alice".to_string(),
        branch: "feature/unpushed-merge".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Mergeable,
        head_sha: pushed_sha,
    });

    let blocked = pr_merge_with_provider(
        PrMergeOptions {
            name: Some("unpushed-merge"),
            strategy: MergeStrategy::Squash,
            force: false,
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    );
    assert!(
        blocked.is_err(),
        "pr merge must abort when local HEAD has unpushed commits differing from PR head_sha"
    );
    assert!(
        provider.merged_calls().is_empty(),
        "provider.merge_pr must NOT be called when unpushed commits exist"
    );
    assert!(wt_path.exists());
    assert!(git_claw::infra::git::git_branch_exists(repo_path, "feature/unpushed-merge").unwrap());

    // With --force, merge proceeds
    let _ = simulate_remote_squash_merge(remote_dir.path(), "pushed.rs", "// pushed\n", None);
    let forced = pr_merge_with_provider(
        PrMergeOptions {
            name: Some("unpushed-merge"),
            strategy: MergeStrategy::Squash,
            force: true,
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("forced pr merge succeeds");
    assert_eq!(forced.number, 802);
    assert_eq!(provider.merged_calls().len(), 1);
    assert!(!wt_path.exists());
}

#[test]
fn test_pr_sync_cleans_orphaned_manually_deleted_worktree_branch() {
    let _cd_guard = TARGET_CD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "orphan-wt",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start orphan-wt");

    let wt_path = wt_parent.path().join("orphan-wt");
    commit_in_dir(&wt_path, "orphan.rs", "// orphan\n", "feat: orphan");
    let wt_sha = git_claw::infra::git::git_head_oid(&wt_path).expect("wt sha");
    simulate_remote_squash_merge(remote_dir.path(), "orphan.rs", "// orphan\n", None);

    // Manually delete worktree folder WITHOUT running `git worktree prune`
    fs::remove_dir_all(&wt_path).expect("manual delete worktree dir");
    assert!(!wt_path.exists());

    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 803,
        url: "https://github.com/acme/demo/pull/803".to_string(),
        title: "Orphan wt".to_string(),
        author: "alice".to_string(),
        branch: "feature/orphan-wt".to_string(),
        base: "main".to_string(),
        state: PrState::Merged,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Unknown,
        head_sha: wt_sha,
    });

    let summary = pr_sync_with_provider(
        PrSyncOptions {
            name: Some("orphan-wt"),
            repo_root: Some(repo_path),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("pr sync must prune stale worktree metadata and delete branch cleanly");

    assert_eq!(summary.synced.len(), 1);
    assert!(!git_claw::infra::git::git_branch_exists(repo_path, "feature/orphan-wt").unwrap());
}

#[test]
fn test_cli_gh_and_glab_fallback_error_handling_and_keep_remote() {
    let _cd_guard = TARGET_CD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (_remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    // 1. Test GitLab fallback from `mr view` to `mr list --source-branch ... --all --output json`
    //    AND `--remove-source-branch=false` when `--keep-remote` is set
    let glab_cfg = format!(
        "[project]\nmain_branch = \"main\"\nworktree_root = \"{}\"\npr_provider = \"gitlab\"\n",
        wt_parent.path().display()
    );
    fs::write(repo_path.join(".git-claw.toml"), glab_cfg).expect("write glab cfg");
    let _ = Command::new("git")
        .args(["add", ".git-claw.toml"])
        .current_dir(repo_path)
        .output();
    let _ = Command::new("git")
        .args(["commit", "-m", "chore: gitlab"])
        .current_dir(repo_path)
        .output();

    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "glab-merged",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start glab-merged");
    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "glab-keep",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start glab-keep");

    let fake_bin = tempdir().expect("fake bin");
    let merge_args_log = fake_bin.path().join("glab_merge_args.txt");
    let mock_glab = fake_bin.path().join("glab");
    let glab_script = format!(
        r#"#!/bin/sh
if [ "$1" = "mr" ] && [ "$2" = "view" ]; then
    if [ "$3" = "feature/glab-keep" ]; then
        printf '{{"iid":90,"web_url":"https://gitlab.com/a/b/-/merge_requests/90","source_branch":"feature/glab-keep","target_branch":"main","state":"opened","draft":false,"sha":null}}\n'
        exit 0
    fi
    echo "no open merge request available for branch" >&2
    exit 1
fi
if [ "$1" = "mr" ] && [ "$2" = "list" ]; then
    printf '[{{"iid":89,"web_url":"https://gitlab.com/a/b/-/merge_requests/89","source_branch":"feature/glab-merged","target_branch":"main","state":"merged","sha":null,"diff_refs":{{"head_sha":"1234567"}}}}]\n'
    exit 0
fi
if [ "$1" = "mr" ] && [ "$2" = "merge" ]; then
    echo "$@" > "{}"
    exit 0
fi
exit 1
"#,
        merge_args_log.display()
    );
    fs::write(&mock_glab, glab_script).expect("write mock glab");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&mock_glab, fs::Permissions::from_mode(0o755)).expect("chmod glab");
    }

    let path_env = format!(
        "{}:{}",
        fake_bin.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );

    let status_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("bin")
        .current_dir(repo_path)
        .env("PATH", &path_env)
        .args(["pr", "status", "glab-merged", "--json"])
        .output()
        .expect("run glab status");
    assert!(
        status_out.status.success(),
        "glab status failed: {}",
        String::from_utf8_lossy(&status_out.stderr)
    );
    let status_json: serde_json::Value =
        serde_json::from_slice(&status_out.stdout).expect("valid glab status json");
    assert_eq!(status_json["pull_requests"][0]["number"], 89);
    assert_eq!(status_json["pull_requests"][0]["state"], "MERGED");

    let merge_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("bin")
        .current_dir(repo_path)
        .env("PATH", &path_env)
        .args(["pr", "merge", "glab-keep", "--keep-remote", "--json"])
        .output()
        .expect("run glab merge");
    assert!(
        merge_out.status.success(),
        "glab merge failed: {}",
        String::from_utf8_lossy(&merge_out.stderr)
    );
    let logged_args = fs::read_to_string(&merge_args_log).expect("read glab merge args");
    assert!(
        logged_args.contains("--remove-source-branch=false"),
        "expected --remove-source-branch=false in glab merge args, got: {}",
        logged_args
    );

    // 2. Test GitHub fallback to `gh pr list --state all` AND 404 repo/permission error NOT swallowed
    let gh_cfg = format!(
        "[project]\nmain_branch = \"main\"\nworktree_root = \"{}\"\npr_provider = \"github\"\n",
        wt_parent.path().display()
    );
    fs::write(repo_path.join(".git-claw.toml"), gh_cfg).expect("write gh cfg");

    let mock_gh = fake_bin.path().join("gh");
    let gh_script = r#"#!/bin/sh
if [ "$1" = "pr" ] && [ "$2" = "view" ]; then
    if [ "$3" = "feature/glab-merged" ]; then
        echo "no pull requests found for branch" >&2
        exit 1
    fi
    echo "HTTP 404: Not Found (repository access denied)" >&2
    exit 1
fi
if [ "$1" = "pr" ] && [ "$2" = "list" ]; then
    printf '[{"number":91,"url":"https://github.com/a/b/pull/91","headRefName":"feature/glab-merged","baseRefName":"main","state":"MERGED","isDraft":false,"reviewDecision":"APPROVED","mergeable":"UNKNOWN","headRefOid":"abc1234","statusCheckRollup":[]}]\n'
    exit 0
fi
exit 1
"#;
    fs::write(&mock_gh, gh_script).expect("write mock gh");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&mock_gh, fs::Permissions::from_mode(0o755)).expect("chmod gh");
    }

    let gh_list_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("bin")
        .current_dir(repo_path)
        .env("PATH", &path_env)
        .args(["pr", "status", "glab-merged", "--json"])
        .output()
        .expect("run gh fallback status");
    assert!(gh_list_out.status.success());
    let gh_list_json: serde_json::Value =
        serde_json::from_slice(&gh_list_out.stdout).expect("valid gh fallback json");
    assert_eq!(gh_list_json["pull_requests"][0]["number"], 91);
    assert_eq!(gh_list_json["pull_requests"][0]["state"], "MERGED");

    // Create a worktree where mock `gh pr view` returns HTTP 404 Not Found -> MUST error, NOT return NONE!
    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "gh-404",
        isolated: false,
        repo_root: Some(repo_path),
    })
    .expect("start gh-404");

    let gh_404_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("bin")
        .current_dir(repo_path)
        .env("PATH", &path_env)
        .args(["pr", "status", "gh-404", "--json"])
        .output()
        .expect("run gh 404 status");
    assert!(
        !gh_404_out.status.success(),
        "HTTP 404 Not Found must fail explicitly instead of silently returning NONE"
    );
}

#[test]
fn test_pr_list_works_with_zero_local_worktrees_and_state_filter() {
    let (_remote_dir, repo_dir, _wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();
    let provider = MockPrProvider::new();

    provider.insert_status(PrStatus {
        number: 21,
        url: "https://github.com/acme/demo/pull/21".to_string(),
        title: "Add team PR review".to_string(),
        author: "alice".to_string(),
        branch: "feature/team-review".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::ReviewRequired,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Mergeable,
        head_sha: "aaa111".to_string(),
    });
    provider.insert_status(PrStatus {
        number: 20,
        url: "https://github.com/acme/demo/pull/20".to_string(),
        title: "Old merged PR".to_string(),
        author: "bob".to_string(),
        branch: "feature/old".to_string(),
        base: "main".to_string(),
        state: PrState::Merged,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Unknown,
        head_sha: "bbb222".to_string(),
    });

    let open_summary = git_claw::workflow::pr::pr_list_with_provider(
        git_claw::workflow::pr::PrListOptions {
            state: "open",
            limit: 30,
            remote: None,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("pr list open");
    assert_eq!(open_summary.pull_requests.len(), 1);
    assert_eq!(open_summary.pull_requests[0].number, 21);
    assert_eq!(open_summary.pull_requests[0].title, "Add team PR review");
    assert_eq!(open_summary.pull_requests[0].author, "alice");

    let all_summary = git_claw::workflow::pr::pr_list_with_provider(
        git_claw::workflow::pr::PrListOptions {
            state: "all",
            limit: 30,
            remote: None,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("pr list all");
    assert_eq!(all_summary.pull_requests.len(), 2);
}

#[test]
fn test_pr_checkout_creates_isolated_worktree_with_slot_and_pr_number() {
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("[ports]\nPORT_WEB = 8000\n");
    let repo_path = repo_dir.path();

    // Simulate a teammate pushing a PR commit to refs/pull/21/head on the bare remote
    let teammate_dir = tempdir().expect("teammate clone");
    assert!(Command::new("git")
        .args([
            "clone",
            &remote_dir.path().to_string_lossy(),
            &teammate_dir.path().to_string_lossy(),
        ])
        .output()
        .expect("clone")
        .status
        .success());
    let _ = Command::new("git")
        .args(["config", "user.name", "Alice"])
        .current_dir(teammate_dir.path())
        .output();
    let _ = Command::new("git")
        .args(["config", "user.email", "alice@test.local"])
        .current_dir(teammate_dir.path())
        .output();
    assert!(Command::new("git")
        .args(["checkout", "-b", "feature/teammate-pr"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("checkout")
        .status
        .success());
    fs::write(teammate_dir.path().join("TEAMMATE.txt"), "review me").expect("write");
    assert!(Command::new("git")
        .args(["add", "TEAMMATE.txt"])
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
        .expect("push")
        .status
        .success());

    let head_sha = git_claw::infra::git::git_head_oid(teammate_dir.path()).expect("head oid");
    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 21,
        url: "https://github.com/acme/demo/pull/21".to_string(),
        title: "Teammate feature".to_string(),
        author: "alice".to_string(),
        branch: "feature/teammate-pr".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::ReviewRequired,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Mergeable,
        head_sha,
    });

    let summary = git_claw::workflow::pr::pr_checkout_with_provider(
        git_claw::workflow::pr::PrCheckoutOptions {
            number: 21,
            name: None,
            isolated: false,
            remote: None,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("pr checkout 21");

    assert_eq!(summary.number, 21);
    assert_eq!(summary.name, "pr-21");
    assert_eq!(summary.slot_id, 1);
    assert_eq!(summary.branch, "feature/teammate-pr");
    assert_eq!(summary.ports.get("PORT_WEB"), Some(&8001));
    let wt_path = wt_parent.path().join("pr-21");
    assert!(wt_path.join(".env.worktree").exists());
    assert_eq!(
        fs::read_to_string(wt_path.join("TEAMMATE.txt")).expect("reads TEAMMATE.txt"),
        "review me"
    );

    // Duplicate checkout of the same PR must be rejected
    let dup = git_claw::workflow::pr::pr_checkout_with_provider(
        git_claw::workflow::pr::PrCheckoutOptions {
            number: 21,
            name: Some("pr-21-again"),
            isolated: false,
            remote: None,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    );
    assert!(dup.is_err(), "duplicate PR checkout must fail");
}

#[test]
fn test_pr_approve_open_and_merge_by_number_from_main() {
    let (_remote_dir, repo_dir, _wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();
    let provider = MockPrProvider::new();

    provider.insert_status(PrStatus {
        number: 21,
        url: "https://github.com/acme/demo/pull/21".to_string(),
        title: "Teammate fix".to_string(),
        author: "alice".to_string(),
        branch: "feature/teammate-fix".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::ReviewRequired,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Mergeable,
        head_sha: "abc1234".to_string(),
    });

    // Approve by #21 from main with comment
    let approve = git_claw::workflow::pr::pr_approve_with_provider(
        git_claw::workflow::pr::PrApproveOptions {
            name: Some("#21"),
            comment: Some("LGTM"),
            remote: None,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("pr approve #21");
    assert_eq!(approve.number, 21);
    assert!(approve.approved);
    assert_eq!(
        provider.approved_calls(),
        vec![(21, Some("LGTM".to_string()))]
    );

    // Open by number from main without local worktree
    pr_open_with_provider(
        PrOpenOptions {
            name: Some("21"),
            remote: None,
            repo_root: Some(repo_path),
        },
        &provider,
    )
    .expect("pr open 21");
    assert_eq!(provider.opened_number_calls(), vec![21]);

    // Merge by number from main without local worktree
    let merge = pr_merge_with_provider(
        PrMergeOptions {
            name: Some("21"),
            strategy: MergeStrategy::Squash,
            remote: None,
            keep_remote: false,
            force: false,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("pr merge 21 from main");
    assert_eq!(merge.number, 21);
    assert_eq!(merge.slot_id, None);
    assert_eq!(merge.name, "pr-21");
    assert_eq!(
        provider.merged_number_calls(),
        vec![(21, MergeStrategy::Squash, true)]
    );
}

#[test]
fn test_pr_checkout_fallback_branch_ref_approve_from_worktree_and_merge_by_number_cleanup() {
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    // Push a plain branch ref (no refs/pull/33/head) to verify branch-ref fallback
    let teammate_dir = tempdir().expect("teammate clone");
    assert!(Command::new("git")
        .args([
            "clone",
            &remote_dir.path().to_string_lossy(),
            &teammate_dir.path().to_string_lossy(),
        ])
        .output()
        .expect("clone")
        .status
        .success());
    let _ = Command::new("git")
        .args(["config", "user.name", "Bob"])
        .current_dir(teammate_dir.path())
        .output();
    let _ = Command::new("git")
        .args(["config", "user.email", "bob@test.local"])
        .current_dir(teammate_dir.path())
        .output();
    assert!(Command::new("git")
        .args(["checkout", "-b", "feature/fallback-pr"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("checkout")
        .status
        .success());
    fs::write(teammate_dir.path().join("FALLBACK.txt"), "branch ref ok").expect("write");
    assert!(Command::new("git")
        .args(["add", "FALLBACK.txt"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("add")
        .status
        .success());
    assert!(Command::new("git")
        .args(["commit", "-m", "feat: fallback ref"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("commit")
        .status
        .success());
    assert!(Command::new("git")
        .args(["push", "-u", "origin", "feature/fallback-pr"])
        .current_dir(teammate_dir.path())
        .output()
        .expect("push")
        .status
        .success());

    let head_sha = git_claw::infra::git::git_head_oid(teammate_dir.path()).expect("head oid");
    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 33,
        url: "https://github.com/acme/demo/pull/33".to_string(),
        title: "Fallback branch PR".to_string(),
        author: "bob".to_string(),
        branch: "feature/fallback-pr".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::ReviewRequired,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Mergeable,
        head_sha,
    });

    let checked_out = git_claw::workflow::pr::pr_checkout_with_provider(
        git_claw::workflow::pr::PrCheckoutOptions {
            number: 33,
            name: Some("review-33"),
            isolated: false,
            remote: None,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("pr checkout fallback");
    let wt_path = wt_parent.path().join("review-33");
    assert_eq!(checked_out.name, "review-33");
    assert_eq!(
        fs::read_to_string(wt_path.join("FALLBACK.txt")).expect("reads FALLBACK.txt"),
        "branch ref ok"
    );

    // Approve from inside the review worktree with name: None
    let approved = git_claw::workflow::pr::pr_approve_with_provider(
        git_claw::workflow::pr::PrApproveOptions {
            name: None,
            comment: None,
            remote: None,
            repo_root: Some(&wt_path),
        },
        &provider,
        true,
    )
    .expect("pr approve from worktree");
    assert_eq!(approved.number, 33);
    assert_eq!(provider.approved_calls(), vec![(33, None)]);

    // Merge by PR number when a local review worktree exists -> tears down worktree & frees slot!
    let merged = pr_merge_with_provider(
        PrMergeOptions {
            name: Some("33"),
            strategy: MergeStrategy::Squash,
            remote: None,
            keep_remote: false,
            force: false,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("pr merge 33 with local worktree");
    assert_eq!(merged.number, 33);
    assert_eq!(merged.slot_id, Some(1));
    assert_eq!(merged.name, "review-33");
    assert!(!wt_path.exists(), "review worktree should be cleaned up");
}

#[test]
fn test_fork_pr_checkout_status_approve_open_and_merge_use_pr_number() {
    let (remote_dir, repo_dir, wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    // Simulate a fork PR whose head branch is named "main" (pushed to refs/pull/44/head)
    let fork_dir = tempdir().expect("fork clone");
    assert!(Command::new("git")
        .args([
            "clone",
            &remote_dir.path().to_string_lossy(),
            &fork_dir.path().to_string_lossy(),
        ])
        .output()
        .expect("clone")
        .status
        .success());
    let _ = Command::new("git")
        .args(["config", "user.name", "ForkContributor"])
        .current_dir(fork_dir.path())
        .output();
    let _ = Command::new("git")
        .args(["config", "user.email", "fork@test.local"])
        .current_dir(fork_dir.path())
        .output();
    fs::write(fork_dir.path().join("FORK.txt"), "from fork main").expect("write");
    assert!(Command::new("git")
        .args(["add", "FORK.txt"])
        .current_dir(fork_dir.path())
        .output()
        .expect("add")
        .status
        .success());
    assert!(Command::new("git")
        .args(["commit", "-m", "feat: fork PR"])
        .current_dir(fork_dir.path())
        .output()
        .expect("commit")
        .status
        .success());
    assert!(Command::new("git")
        .args(["push", "origin", "HEAD:refs/pull/44/head"])
        .current_dir(fork_dir.path())
        .output()
        .expect("push")
        .status
        .success());

    let head_sha = git_claw::infra::git::git_head_oid(fork_dir.path()).expect("head oid");
    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 44,
        url: "https://github.com/acme/demo/pull/44".to_string(),
        title: "Fork PR from main".to_string(),
        author: "forker".to_string(),
        branch: "main".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::ReviewRequired,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Mergeable,
        head_sha,
    });

    // Checkout falls back to local branch "pr/44" because pr.branch == main_branch
    let checked = git_claw::workflow::pr::pr_checkout_with_provider(
        git_claw::workflow::pr::PrCheckoutOptions {
            number: 44,
            name: None,
            isolated: false,
            remote: None,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("pr checkout 44");
    assert_eq!(checked.branch, "pr/44");
    let wt_path = wt_parent.path().join("pr-44");

    // pr status from inside review worktree must resolve PR #44 via slot.pr_number
    let status = pr_status_with_provider(
        PrStatusOptions {
            name: None,
            all: false,
            remote: None,
            repo_root: Some(&wt_path),
        },
        &provider,
        true,
    )
    .expect("pr status in fork review worktree");
    assert_eq!(status.pull_requests.len(), 1);
    assert_eq!(status.pull_requests[0].number, Some(44));
    assert_eq!(status.pull_requests[0].state, "OPEN");

    // pr approve from inside review worktree must resolve PR #44 via slot.pr_number
    let approved = git_claw::workflow::pr::pr_approve_with_provider(
        git_claw::workflow::pr::PrApproveOptions {
            name: None,
            comment: Some("Looks good"),
            remote: None,
            repo_root: Some(&wt_path),
        },
        &provider,
        true,
    )
    .expect("pr approve in fork review worktree");
    assert_eq!(approved.number, 44);
    assert_eq!(
        provider.approved_calls(),
        vec![(44, Some("Looks good".to_string()))]
    );

    // pr open 44 must call open_pr_by_number(44), not open_pr("pr/44")
    pr_open_with_provider(
        PrOpenOptions {
            name: Some("44"),
            remote: None,
            repo_root: Some(repo_path),
        },
        &provider,
    )
    .expect("pr open 44");
    assert_eq!(provider.opened_number_calls(), vec![44]);
    assert!(provider.opened_calls().is_empty());

    // pr merge 44 must merge via merge_pr_by_number(44) and tear down the review worktree
    let merged = pr_merge_with_provider(
        PrMergeOptions {
            name: Some("44"),
            strategy: MergeStrategy::Squash,
            remote: None,
            keep_remote: true,
            force: false,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("pr merge 44");
    assert_eq!(merged.number, 44);
    assert_eq!(merged.slot_id, Some(1));
    assert!(!wt_path.exists());
    assert_eq!(
        provider.merged_number_calls(),
        vec![(44, MergeStrategy::Squash, false)]
    );
}

#[test]
fn test_pr_checkout_falls_back_when_pr_branch_checked_out_in_primary_repo() {
    let (remote_dir, repo_dir, _wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    // Check out feature/active-in-primary directly in the primary repository
    assert!(Command::new("git")
        .args(["checkout", "-b", "feature/active-in-primary"])
        .current_dir(repo_path)
        .output()
        .expect("checkout primary")
        .status
        .success());
    fs::write(repo_path.join("PRIMARY.txt"), "active").expect("write");
    assert!(Command::new("git")
        .args(["add", "PRIMARY.txt"])
        .current_dir(repo_path)
        .output()
        .expect("add")
        .status
        .success());
    assert!(Command::new("git")
        .args(["commit", "-m", "feat: primary branch"])
        .current_dir(repo_path)
        .output()
        .expect("commit")
        .status
        .success());
    assert!(Command::new("git")
        .args(["push", "origin", "HEAD:refs/pull/45/head"])
        .current_dir(repo_path)
        .output()
        .expect("push")
        .status
        .success());
    let _ = remote_dir;

    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 45,
        url: "https://github.com/acme/demo/pull/45".to_string(),
        title: "Active in primary".to_string(),
        author: "alice".to_string(),
        branch: "feature/active-in-primary".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::ReviewRequired,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Mergeable,
        head_sha: String::new(),
    });

    let summary = git_claw::workflow::pr::pr_checkout_with_provider(
        git_claw::workflow::pr::PrCheckoutOptions {
            number: 45,
            name: None,
            isolated: false,
            remote: None,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("pr checkout falls back to pr/45 when branch is checked out in primary");
    assert_eq!(summary.branch, "pr/45");
}

#[test]
fn test_pr_merge_by_number_without_worktree_deletes_or_keeps_remote_branch() {
    let (_remote_dir, repo_dir, _wt_parent) = setup_repo_with_remote("");
    let repo_path = repo_dir.path();

    // Push two remote branches directly
    for br in ["feature/remote-del", "feature/remote-keep"] {
        assert!(Command::new("git")
            .args(["push", "origin", &format!("HEAD:refs/heads/{}", br)])
            .current_dir(repo_path)
            .output()
            .expect("push remote branch")
            .status
            .success());
    }

    let provider = MockPrProvider::new();
    provider.insert_status(PrStatus {
        number: 46,
        url: "https://github.com/acme/demo/pull/46".to_string(),
        title: "Delete remote".to_string(),
        author: "alice".to_string(),
        branch: "feature/remote-del".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Mergeable,
        head_sha: String::new(),
    });
    provider.insert_status(PrStatus {
        number: 47,
        url: "https://github.com/acme/demo/pull/47".to_string(),
        title: "Keep remote".to_string(),
        author: "bob".to_string(),
        branch: "feature/remote-keep".to_string(),
        base: "main".to_string(),
        state: PrState::Open,
        review_decision: ReviewDecision::Approved,
        checks_state: ChecksState::Passing,
        mergeable: MergeableState::Mergeable,
        head_sha: String::new(),
    });

    // Merge #46 with keep_remote: false -> remote branch must actually be deleted
    let del_summary = pr_merge_with_provider(
        PrMergeOptions {
            name: Some("46"),
            strategy: MergeStrategy::Squash,
            remote: None,
            keep_remote: false,
            force: false,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("merge #46");
    assert!(del_summary.remote_deleted);
    assert!(
        !git_claw::infra::git::git_remote_branch_exists(repo_path, "origin", "feature/remote-del")
            .expect("check remote"),
        "remote branch feature/remote-del should have been deleted"
    );

    // Merge #47 with keep_remote: true -> remote branch must remain on remote
    let keep_summary = pr_merge_with_provider(
        PrMergeOptions {
            name: Some("47"),
            strategy: MergeStrategy::Squash,
            remote: None,
            keep_remote: true,
            force: false,
            repo_root: Some(repo_path),
        },
        &provider,
        true,
    )
    .expect("merge #47");
    assert!(!keep_summary.remote_deleted);
    assert!(
        git_claw::infra::git::git_remote_branch_exists(repo_path, "origin", "feature/remote-keep")
            .expect("check remote"),
        "remote branch feature/remote-keep should have been preserved"
    );
}
