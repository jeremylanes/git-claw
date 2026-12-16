//! Integration tests for issue workflows (`list`, `view`, `start`) and PR `Closes #<id>` auto-linking.

use git_claw::core::branch::BranchType;
use git_claw::infra::error::PrError;
use git_claw::infra::git::resolve_git_common_dir;
use git_claw::infra::pr::{
    CreatePrRequest, IssueInfo, IssueListFilter, IssueProvider, MergePrRequest, PrInfo, PrProvider,
    PrState, PrStatus,
};
use git_claw::infra::registry::SlotRegistry;
use git_claw::workflow::issue::{
    issue_list_with_provider, issue_start_with_provider, issue_view_with_provider,
    IssueListOptions, IssueStartOptions, IssueViewOptions,
};
use git_claw::workflow::list::list_worktrees_summary;
use git_claw::workflow::pr::{
    ensure_issue_closing_reference, pr_create_with_provider, PrCreateOptions,
};
use git_claw::workflow::{start_worktree, StartOptions};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use tempfile::tempdir;

#[derive(Debug, Clone)]
struct RecordedListCall {
    mine: bool,
    label: Option<String>,
    limit: u32,
}

#[derive(Debug, Default)]
struct MockIssueProvider {
    issues: Mutex<BTreeMap<u64, IssueInfo>>,
    list_calls: Mutex<Vec<RecordedListCall>>,
    opened: Mutex<Vec<u64>>,
}

impl MockIssueProvider {
    fn new(items: Vec<IssueInfo>) -> Self {
        let mut map = BTreeMap::new();
        for item in items {
            map.insert(item.number, item);
        }
        Self {
            issues: Mutex::new(map),
            list_calls: Mutex::new(Vec::new()),
            opened: Mutex::new(Vec::new()),
        }
    }

    fn list_calls(&self) -> Vec<RecordedListCall> {
        self.list_calls.lock().unwrap().clone()
    }

    fn opened_calls(&self) -> Vec<u64> {
        self.opened.lock().unwrap().clone()
    }
}

impl IssueProvider for MockIssueProvider {
    fn list_issues(
        &self,
        _repo_root: &Path,
        filter: &IssueListFilter<'_>,
    ) -> Result<Vec<IssueInfo>, PrError> {
        self.list_calls.lock().unwrap().push(RecordedListCall {
            mine: filter.mine,
            label: filter.label.map(|s| s.to_string()),
            limit: filter.limit,
        });

        let guard = self.issues.lock().unwrap();
        let mut results: Vec<IssueInfo> = guard
            .values()
            .filter(|issue| !issue.state.eq_ignore_ascii_case("closed"))
            .filter(|issue| match filter.label {
                Some(lbl) => issue.labels.iter().any(|l| l.eq_ignore_ascii_case(lbl)),
                None => true,
            })
            .cloned()
            .collect();
        results.truncate(filter.limit as usize);
        Ok(results)
    }

    fn get_issue(&self, _repo_root: &Path, number: u64) -> Result<IssueInfo, PrError> {
        self.issues
            .lock()
            .unwrap()
            .get(&number)
            .cloned()
            .ok_or_else(|| PrError::CommandFailed {
                command: format!("gh issue view {}", number),
                message: format!("issue #{} not found", number),
            })
    }

    fn open_issue(&self, _repo_root: &Path, number: u64) -> Result<(), PrError> {
        self.opened.lock().unwrap().push(number);
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct RecordedCreatePr {
    branch: String,
    title: Option<String>,
    body: Option<String>,
}

#[derive(Debug, Default)]
struct MockPrProvider {
    created: Mutex<Vec<RecordedCreatePr>>,
}

impl MockPrProvider {
    fn created_calls(&self) -> Vec<RecordedCreatePr> {
        self.created.lock().unwrap().clone()
    }
}

impl PrProvider for MockPrProvider {
    fn create_pr(&self, req: &CreatePrRequest<'_>) -> Result<PrInfo, PrError> {
        let mut guard = self.created.lock().unwrap();
        let number = (guard.len() as u64) + 100;
        guard.push(RecordedCreatePr {
            branch: req.branch.to_string(),
            title: req.title.map(|s| s.to_string()),
            body: req.body.map(|s| s.to_string()),
        });
        Ok(PrInfo {
            number,
            url: format!("https://github.com/acme/demo/pull/{}", number),
            branch: req.branch.to_string(),
            base: req.base.to_string(),
            state: if req.draft {
                PrState::Draft
            } else {
                PrState::Open
            },
            draft: req.draft,
        })
    }

    fn get_pr_status(&self, _repo_root: &Path, _branch: &str) -> Result<Option<PrStatus>, PrError> {
        Ok(None)
    }

    fn merge_pr(&self, _req: &MergePrRequest<'_>) -> Result<(), PrError> {
        Ok(())
    }

    fn open_pr(&self, _repo_root: &Path, _branch: &str) -> Result<(), PrError> {
        Ok(())
    }

    fn list_prs(
        &self,
        _repo_root: &Path,
        _filter: &git_claw::infra::pr::PrListFilter<'_>,
    ) -> Result<Vec<PrStatus>, PrError> {
        Ok(vec![])
    }

    fn get_pr_by_number(&self, _repo_root: &Path, number: u64) -> Result<PrStatus, PrError> {
        Err(PrError::CommandFailed {
            command: format!("mock pr view {}", number),
            message: "not found".to_string(),
        })
    }

    fn approve_pr(
        &self,
        _repo_root: &Path,
        _number: u64,
        _comment: Option<&str>,
    ) -> Result<(), PrError> {
        Ok(())
    }

    fn open_pr_by_number(&self, _repo_root: &Path, _number: u64) -> Result<(), PrError> {
        Ok(())
    }

    fn merge_pr_by_number(
        &self,
        _repo_root: &Path,
        number: u64,
        _strategy: git_claw::infra::pr::MergeStrategy,
        _delete_remote: bool,
    ) -> Result<PrInfo, PrError> {
        Ok(PrInfo {
            number,
            url: format!("https://github.com/acme/demo/pull/{}", number),
            branch: format!("pr/{}", number),
            base: "main".to_string(),
            state: PrState::Merged,
            draft: false,
        })
    }
}

fn setup_repo_with_remote() -> (tempfile::TempDir, tempfile::TempDir, tempfile::TempDir) {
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
        .expect("git remote add");
    assert!(add_remote.status.success());

    fs::write(repo_path.join("README.md"), "# Issue Workflow Test\n").expect("write readme");
    let config = format!(
        "[project]\nmain_branch = \"main\"\nworktree_root = \"{}\"\npr_provider = \"github\"\n\n[ports]\nweb = 8000\n",
        wt_parent.path().display()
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
        .expect("git push");
    assert!(push.status.success());

    (remote_dir, repo_dir, wt_parent)
}

fn sample_issue(number: u64, title: &str, state: &str, labels: &[&str]) -> IssueInfo {
    IssueInfo {
        number,
        title: title.to_string(),
        body: format!("Body for issue #{}", number),
        state: state.to_string(),
        url: format!("https://github.com/acme/demo/issues/{}", number),
        labels: labels.iter().map(|s| s.to_string()).collect(),
        assignees: vec!["alice".to_string()],
    }
}

#[test]
fn test_issue_list_filters_and_summary() {
    let (_remote, repo_dir, _wt_parent) = setup_repo_with_remote();
    let provider = MockIssueProvider::new(vec![
        sample_issue(42, "Fix OAuth2 crash", "OPEN", &["bug"]),
        sample_issue(43, "Add dark mode", "OPEN", &["enhancement"]),
        sample_issue(44, "Old closed bug", "CLOSED", &["bug"]),
    ]);

    let summary = issue_list_with_provider(
        IssueListOptions {
            mine: true,
            label: Some("bug"),
            limit: 10,
            remote: None,
            repo_root: Some(repo_dir.path()),
        },
        &provider,
        true,
    )
    .expect("lists open issues");

    assert_eq!(summary.issues.len(), 1);
    assert_eq!(summary.issues[0].number, 42);
    assert_eq!(summary.issues[0].title, "Fix OAuth2 crash");
    assert_eq!(summary.issues[0].labels, vec!["bug".to_string()]);

    let calls = provider.list_calls();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].mine);
    assert_eq!(calls[0].label.as_deref(), Some("bug"));
    assert_eq!(calls[0].limit, 10);
}

#[test]
fn test_issue_view_details_and_web_mode() {
    let (_remote, repo_dir, _wt_parent) = setup_repo_with_remote();
    let provider = MockIssueProvider::new(vec![sample_issue(
        42,
        "Fix OAuth2 crash",
        "OPEN",
        &["bug", "auth"],
    )]);

    let summary = issue_view_with_provider(
        IssueViewOptions {
            number: 42,
            remote: None,
            web: false,
            repo_root: Some(repo_dir.path()),
        },
        &provider,
        true,
    )
    .expect("views issue");

    assert_eq!(summary.number, 42);
    assert_eq!(summary.title, "Fix OAuth2 crash");
    assert_eq!(summary.body, "Body for issue #42");
    assert!(provider.opened_calls().is_empty());

    let web_summary = issue_view_with_provider(
        IssueViewOptions {
            number: 42,
            remote: None,
            web: true,
            repo_root: Some(repo_dir.path()),
        },
        &provider,
        true,
    )
    .expect("views issue in web mode");

    assert_eq!(web_summary.number, 42);
    assert_eq!(provider.opened_calls(), vec![42]);
}

#[test]
fn test_issue_start_infers_types_persists_slot_and_supports_overrides() {
    let (_remote, repo_dir, wt_parent) = setup_repo_with_remote();
    let provider = MockIssueProvider::new(vec![
        sample_issue(42, "Fix OAuth2 login crash!", "OPEN", &["bug"]),
        sample_issue(99, "Rotate leaked signing key", "OPEN", &["security"]),
        sample_issue(105, "Add dark mode toggle", "OPEN", &["enhancement"]),
        sample_issue(106, "Custom override issue", "OPEN", &["bug"]),
    ]);

    let bug_start = issue_start_with_provider(
        IssueStartOptions {
            number: 42,
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("starts bugfix worktree for #42");

    assert_eq!(bug_start.slot_id, 1);
    assert_eq!(bug_start.name, "42-fix-oauth2-login-crash");
    assert_eq!(bug_start.branch, "bugfix/42-fix-oauth2-login-crash");
    assert_eq!(bug_start.issue_number, 42);
    assert_eq!(bug_start.issue_title, "Fix OAuth2 login crash!");
    assert_eq!(bug_start.issue_labels, vec!["bug".to_string()]);
    assert_eq!(bug_start.issue_body, "Body for issue #42");
    assert!(wt_parent.path().join("42-fix-oauth2-login-crash").exists());

    // Verify SlotRecord persisted issue_number and issue_title
    let common_dir = resolve_git_common_dir(Some(repo_dir.path())).expect("common dir");
    let registry =
        SlotRegistry::load_or_empty(&common_dir.join("claw/slots.json")).expect("load registry");
    let slot = registry.find_by_issue(42).expect("slot linked to issue 42");
    assert_eq!(slot.issue_number, Some(42));
    assert_eq!(slot.issue_title.as_deref(), Some("Fix OAuth2 login crash!"));

    // Verify list_worktrees_summary exposes issue_number
    let list_summary = list_worktrees_summary(Some(repo_dir.path())).expect("list summary");
    assert_eq!(list_summary.worktrees.len(), 1);
    assert_eq!(list_summary.worktrees[0].issue_number, Some(42));

    let hotfix_start = issue_start_with_provider(
        IssueStartOptions {
            number: 99,
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("starts hotfix worktree for #99");
    assert_eq!(hotfix_start.branch, "hotfix/99-rotate-leaked-signing-key");

    let feat_start = issue_start_with_provider(
        IssueStartOptions {
            number: 105,
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("starts feature worktree for #105");
    assert_eq!(feat_start.branch, "feature/105-add-dark-mode-toggle");

    // Explicit --type and --name override inferred defaults
    let custom_start = issue_start_with_provider(
        IssueStartOptions {
            number: 106,
            branch_type: Some(BranchType::Feature),
            name: Some("custom-slug"),
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("starts overridden worktree for #106");
    assert_eq!(custom_start.name, "custom-slug");
    assert_eq!(custom_start.branch, "feature/custom-slug");
    assert_eq!(custom_start.issue_number, 106);
}

#[test]
fn test_issue_start_rejects_duplicate_active_worktree_and_closed_issues() {
    let (_remote, repo_dir, _wt_parent) = setup_repo_with_remote();
    let provider = MockIssueProvider::new(vec![
        sample_issue(42, "Active issue", "OPEN", &["bug"]),
        sample_issue(50, "Already closed issue", "CLOSED", &["bug"]),
    ]);

    issue_start_with_provider(
        IssueStartOptions {
            number: 42,
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("first start succeeds");

    let dup_err = issue_start_with_provider(
        IssueStartOptions {
            number: 42,
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect_err("duplicate issue start must fail");
    assert!(
        dup_err.to_string().contains("42-active-issue"),
        "error should name existing worktree, got: {}",
        dup_err
    );

    let closed_err = issue_start_with_provider(
        IssueStartOptions {
            number: 50,
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect_err("closed issue must fail without --force");
    assert!(
        closed_err
            .to_string()
            .to_ascii_lowercase()
            .contains("closed"),
        "expected closed issue error, got: {}",
        closed_err
    );

    let forced = issue_start_with_provider(
        IssueStartOptions {
            number: 50,
            force: true,
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &provider,
        true,
    )
    .expect("closed issue succeeds with --force");
    assert_eq!(forced.issue_number, 50);
}

#[test]
fn test_ensure_issue_closing_reference_cases() {
    assert_eq!(ensure_issue_closing_reference(None, 42), "Closes #42");
    assert_eq!(
        ensure_issue_closing_reference(Some("   \n\t "), 42),
        "Closes #42"
    );
    assert_eq!(
        ensure_issue_closing_reference(Some("Refactor auth flow"), 42),
        "Refactor auth flow\n\nCloses #42"
    );
    assert_eq!(
        ensure_issue_closing_reference(Some("Refactor auth flow\n"), 42),
        "Refactor auth flow\n\nCloses #42"
    );

    // Existing closing keywords must not be duplicated
    for existing in [
        "Closes #42",
        "close #42",
        "CLOSED #42",
        "Fixes #42",
        "fix #42.",
        "fixed #42\nMore details",
        "Resolves #42",
        "resolve #42",
        "RESOLVED #42",
        "Closes: #42",
        "Work complete.\n\nFixes #42",
    ] {
        assert_eq!(
            ensure_issue_closing_reference(Some(existing), 42),
            existing,
            "should not duplicate closing keyword in: {}",
            existing
        );
    }

    // Partial number match (#420 != #42) and non-closing keywords must still append
    assert_eq!(
        ensure_issue_closing_reference(Some("Closes #420"), 42),
        "Closes #420\n\nCloses #42"
    );
    assert_eq!(
        ensure_issue_closing_reference(Some("Related to #42"), 42),
        "Related to #42\n\nCloses #42"
    );
    assert_eq!(
        ensure_issue_closing_reference(Some("MyFixes #42"), 42),
        "MyFixes #42\n\nCloses #42"
    );
}

#[test]
fn test_pr_create_auto_links_issue_and_defaults_title() {
    let (_remote, repo_dir, _wt_parent) = setup_repo_with_remote();
    let issue_provider = MockIssueProvider::new(vec![
        sample_issue(42, "Fix login timeout", "OPEN", &["bug"]),
        sample_issue(43, "Add metrics endpoint", "OPEN", &["enhancement"]),
        sample_issue(44, "Patch allocator leak", "OPEN", &["bug"]),
    ]);
    let pr_provider = MockPrProvider::default();

    // 1. Issue worktree with omitted title & body -> defaults title + injects Closes #42
    let wt42 = issue_start_with_provider(
        IssueStartOptions {
            number: 42,
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &issue_provider,
        true,
    )
    .expect("start #42");

    pr_create_with_provider(
        PrCreateOptions {
            name: Some(&wt42.name),
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &pr_provider,
        true,
    )
    .expect("create PR for #42");

    // 2. Issue worktree with explicit title & body -> preserves title, appends Closes #43
    let wt43 = issue_start_with_provider(
        IssueStartOptions {
            number: 43,
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &issue_provider,
        true,
    )
    .expect("start #43");

    pr_create_with_provider(
        PrCreateOptions {
            name: Some(&wt43.name),
            title: Some("Custom PR title"),
            body: Some("Implemented metrics"),
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &pr_provider,
        true,
    )
    .expect("create PR for #43");

    // 3. Issue worktree with existing Fixes #44 in body -> does NOT duplicate Closes #44
    let wt44 = issue_start_with_provider(
        IssueStartOptions {
            number: 44,
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &issue_provider,
        true,
    )
    .expect("start #44");

    pr_create_with_provider(
        PrCreateOptions {
            name: Some(&wt44.name),
            body: Some("Fixes #44 in memory pool"),
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &pr_provider,
        true,
    )
    .expect("create PR for #44");

    // 4. Plain non-issue worktree -> leaves title and body untouched
    start_worktree(StartOptions {
        branch_type: BranchType::Feature,
        name: "plain-feature",
        isolated: false,
        repo_root: Some(repo_dir.path()),
    })
    .expect("start plain-feature");

    pr_create_with_provider(
        PrCreateOptions {
            name: Some("plain-feature"),
            repo_root: Some(repo_dir.path()),
            ..Default::default()
        },
        &pr_provider,
        true,
    )
    .expect("create PR for plain-feature");

    let calls = pr_provider.created_calls();
    assert_eq!(calls.len(), 4);

    assert_eq!(calls[0].branch, "bugfix/42-fix-login-timeout");
    assert_eq!(calls[0].title.as_deref(), Some("Fix login timeout"));
    assert_eq!(calls[0].body.as_deref(), Some("Closes #42"));

    assert_eq!(calls[1].title.as_deref(), Some("Custom PR title"));
    assert_eq!(
        calls[1].body.as_deref(),
        Some("Implemented metrics\n\nCloses #43")
    );

    assert_eq!(calls[2].title.as_deref(), Some("Patch allocator leak"));
    assert_eq!(calls[2].body.as_deref(), Some("Fixes #44 in memory pool"));

    assert_eq!(calls[3].title, None);
    assert_eq!(calls[3].body, None);
}

#[test]
fn test_cli_issue_gh_and_glab_e2e_with_pr_create_closes() {
    let (_remote, repo_dir, wt_parent) = setup_repo_with_remote();
    let repo_path = repo_dir.path();
    let fake_bin = tempdir().expect("fake bin");
    let args_log = fake_bin.path().join("gh_args.log");

    let mock_gh = fake_bin.path().join("gh");
    let gh_script = format!(
        r#"#!/bin/sh
echo "$@" >> "{}"
if [ "$1" = "issue" ] && [ "$2" = "list" ]; then
    printf '[{{"number":42,"title":"Fix login crash","body":"Stack trace","state":"OPEN","url":"https://github.com/acme/demo/issues/42","labels":[{{"name":"bug"}}],"assignees":[{{"login":"alice"}}]}}]\n'
    exit 0
fi
if [ "$1" = "issue" ] && [ "$2" = "view" ]; then
    printf '{{"number":42,"title":"Fix login crash","body":"Stack trace","state":"OPEN","url":"https://github.com/acme/demo/issues/42","labels":[{{"name":"bug"}}],"assignees":[{{"login":"alice"}}]}}\n'
    exit 0
fi
if [ "$1" = "pr" ] && [ "$2" = "view" ]; then
    echo "no pull requests found" >&2
    exit 1
fi
if [ "$1" = "pr" ] && [ "$2" = "list" ]; then
    printf '[]\n'
    exit 0
fi
if [ "$1" = "pr" ] && [ "$2" = "create" ]; then
    echo "https://github.com/acme/demo/pull/101"
    exit 0
fi
exit 1
"#,
        args_log.display()
    );
    fs::write(&mock_gh, gh_script).expect("write mock gh");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&mock_gh, fs::Permissions::from_mode(0o755)).expect("chmod mock gh");
    }

    let orig_path = std::env::var("PATH").unwrap_or_default();
    let test_path = format!("{}:{}", fake_bin.path().display(), orig_path);

    // 1. issue list --mine --label bug --json
    let list_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("binary")
        .current_dir(repo_path)
        .env("PATH", &test_path)
        .args(["issue", "list", "--mine", "--label", "bug", "--json"])
        .output()
        .expect("issue list --json");
    assert!(
        list_out.status.success(),
        "issue list failed: {}",
        String::from_utf8_lossy(&list_out.stderr)
    );
    let list_json: serde_json::Value =
        serde_json::from_slice(&list_out.stdout).expect("valid list json");
    assert_eq!(list_json["issues"][0]["number"], 42);

    // 2. issue view 42 --json
    let view_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("binary")
        .current_dir(repo_path)
        .env("PATH", &test_path)
        .args(["issue", "view", "42", "--json"])
        .output()
        .expect("issue view --json");
    assert!(view_out.status.success());
    let view_json: serde_json::Value =
        serde_json::from_slice(&view_out.stdout).expect("valid view json");
    assert_eq!(view_json["body"], "Stack trace");

    // 3. issue start 42 --json
    let start_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("binary")
        .current_dir(repo_path)
        .env("PATH", &test_path)
        .args(["issue", "start", "42", "--json"])
        .output()
        .expect("issue start --json");
    assert!(
        start_out.status.success(),
        "issue start failed: {}",
        String::from_utf8_lossy(&start_out.stderr)
    );
    let start_json: serde_json::Value =
        serde_json::from_slice(&start_out.stdout).expect("valid start json");
    assert_eq!(start_json["branch"], "bugfix/42-fix-login-crash");
    assert_eq!(start_json["issue_number"], 42);
    assert!(wt_parent.path().join("42-fix-login-crash").exists());

    // 4. pr create auto-links Closes #42 and defaults title to issue title
    let pr_out = assert_cmd::Command::cargo_bin("git-claw")
        .expect("binary")
        .current_dir(repo_path)
        .env("PATH", &test_path)
        .args(["pr", "create", "42-fix-login-crash", "--json"])
        .output()
        .expect("pr create --json");
    assert!(
        pr_out.status.success(),
        "pr create failed: {}",
        String::from_utf8_lossy(&pr_out.stderr)
    );

    let logged = fs::read_to_string(&args_log).expect("read gh args log");
    assert!(
        logged.contains("--assignee @me") && logged.contains("--label bug"),
        "expected gh issue list filters in log:\n{}",
        logged
    );
    assert!(
        logged.contains("pr create")
            && logged.contains("--title Fix login crash")
            && logged.contains("--body Closes #42"),
        "expected gh pr create to include issue title and Closes #42:\n{}",
        logged
    );

    // 5. GitLab (`glab`) E2E check
    let mock_glab = fake_bin.path().join("glab");
    let glab_script = r#"#!/bin/sh
if [ "$1" = "issue" ] && [ "$2" = "list" ]; then
    printf '[{"iid":9,"title":"GitLab bug","description":"Details","state":"opened","web_url":"https://gitlab.com/acme/demo/-/issues/9","labels":["bug"],"assignees":[{"username":"bob"}]}]\n'
    exit 0
fi
if [ "$1" = "issue" ] && [ "$2" = "view" ]; then
    printf '{"iid":9,"title":"GitLab bug","description":"Details","state":"opened","web_url":"https://gitlab.com/acme/demo/-/issues/9","labels":["bug"],"assignees":[{"username":"bob"}]}\n'
    exit 0
fi
exit 1
"#;
    fs::write(&mock_glab, glab_script).expect("write mock glab");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&mock_glab, fs::Permissions::from_mode(0o755))
            .expect("chmod mock glab");
    }

    let glab_config = format!(
        "[project]\nmain_branch = \"main\"\nworktree_root = \"{}\"\npr_provider = \"gitlab\"\n",
        wt_parent.path().display()
    );
    fs::write(repo_path.join(".git-claw.toml"), glab_config).expect("update config to gitlab");

    let glab_list = assert_cmd::Command::cargo_bin("git-claw")
        .expect("binary")
        .current_dir(repo_path)
        .env("PATH", &test_path)
        .args(["issues", "list", "--json"])
        .output()
        .expect("glab issues list --json");
    assert!(
        glab_list.status.success(),
        "glab issues list failed: {}",
        String::from_utf8_lossy(&glab_list.stderr)
    );
    let glab_json: serde_json::Value =
        serde_json::from_slice(&glab_list.stdout).expect("valid glab list json");
    assert_eq!(glab_json["issues"][0]["number"], 9);
    assert_eq!(glab_json["issues"][0]["state"], "OPEN");
}
