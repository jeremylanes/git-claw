use git_claw::infra::error::PrError;
use git_claw::infra::pr::{
    detect_forge_kind, parse_gh_pr_list_json, parse_gh_pr_view_json, parse_glab_mr_list_json,
    parse_glab_mr_view_json, ChecksState, ForgeKind, MergeableState, PrState, ReviewDecision,
};

#[test]
fn test_detect_forge_kind_from_urls_and_overrides() {
    assert_eq!(
        detect_forge_kind("https://github.com/acme/repo.git", None).unwrap(),
        ForgeKind::GitHub
    );
    assert_eq!(
        detect_forge_kind("git@github.com:acme/repo.git", None).unwrap(),
        ForgeKind::GitHub
    );
    assert_eq!(
        detect_forge_kind("https://gitlab.com/acme/repo.git", None).unwrap(),
        ForgeKind::GitLab
    );
    assert_eq!(
        detect_forge_kind("git@gitlab.internal.corp:team/repo.git", None).unwrap(),
        ForgeKind::GitLab
    );
    assert_eq!(
        detect_forge_kind("ssh://git@git.company.local/app.git", Some("github")).unwrap(),
        ForgeKind::GitHub
    );
    assert_eq!(
        detect_forge_kind("ssh://git@git.company.local/app.git", Some("GITLAB")).unwrap(),
        ForgeKind::GitLab
    );

    let bad_override = detect_forge_kind("https://github.com/acme/repo.git", Some("bitbucket"));
    assert!(matches!(bad_override, Err(PrError::UnsupportedProvider(_))));

    let unknown = detect_forge_kind("https://git.example.org/acme/repo.git", None);
    assert!(matches!(unknown, Err(PrError::ForgeDetectionFailed(_))));
}

#[test]
fn test_display_implementations() {
    assert_eq!(PrState::Open.to_string(), "OPEN");
    assert_eq!(PrState::Draft.to_string(), "DRAFT");
    assert_eq!(PrState::Merged.to_string(), "MERGED");
    assert_eq!(PrState::Closed.to_string(), "CLOSED");

    assert_eq!(ReviewDecision::Approved.to_string(), "APPROVED");
    assert_eq!(
        ReviewDecision::ChangesRequested.to_string(),
        "CHANGES_REQUESTED"
    );
    assert_eq!(
        ReviewDecision::ReviewRequired.to_string(),
        "REVIEW_REQUIRED"
    );
    assert_eq!(ReviewDecision::None.to_string(), "NONE");

    assert_eq!(ChecksState::Passing.to_string(), "PASSING");
    assert_eq!(ChecksState::Pending.to_string(), "PENDING");
    assert_eq!(ChecksState::Failing.to_string(), "FAILING");
    assert_eq!(ChecksState::None.to_string(), "NONE");

    assert_eq!(MergeableState::Mergeable.to_string(), "MERGEABLE");
    assert_eq!(MergeableState::Conflicting.to_string(), "CONFLICTING");
    assert_eq!(MergeableState::Unknown.to_string(), "UNKNOWN");
}

#[test]
fn test_parse_gh_pr_view_json_open_approved_passing() {
    let raw = r#"{
        "number": 42,
        "url": "https://github.com/acme/repo/pull/42",
        "headRefName": "feature/auth",
        "baseRefName": "main",
        "state": "OPEN",
        "isDraft": false,
        "reviewDecision": "APPROVED",
        "mergeable": "MERGEABLE",
        "headRefOid": "abcdef1234567890abcdef1234567890abcdef12",
        "statusCheckRollup": [
            {"__typename": "CheckRun", "status": "COMPLETED", "conclusion": "SUCCESS"},
            {"__typename": "CheckRun", "status": "COMPLETED", "conclusion": "SKIPPED"},
            {"__typename": "StatusContext", "state": "SUCCESS"}
        ]
    }"#;

    let status = parse_gh_pr_view_json(raw).expect("parses gh json");
    assert_eq!(status.number, 42);
    assert_eq!(status.url, "https://github.com/acme/repo/pull/42");
    assert_eq!(status.branch, "feature/auth");
    assert_eq!(status.base, "main");
    assert_eq!(status.state, PrState::Open);
    assert_eq!(status.review_decision, ReviewDecision::Approved);
    assert_eq!(status.checks_state, ChecksState::Passing);
    assert_eq!(status.mergeable, MergeableState::Mergeable);
    assert_eq!(status.head_sha, "abcdef1234567890abcdef1234567890abcdef12");
}

#[test]
fn test_parse_gh_pr_view_json_draft_pending_and_failing() {
    let draft_pending = r#"{
        "number": 7,
        "url": "https://github.com/acme/repo/pull/7",
        "headRefName": "feature/wip",
        "baseRefName": "main",
        "state": "OPEN",
        "isDraft": true,
        "reviewDecision": "",
        "mergeable": "CONFLICTING",
        "headRefOid": "1111111111111111111111111111111111111111",
        "statusCheckRollup": [
            {"__typename": "CheckRun", "status": "IN_PROGRESS", "conclusion": ""},
            {"__typename": "CheckRun", "status": "COMPLETED", "conclusion": "SUCCESS"}
        ]
    }"#;

    let status = parse_gh_pr_view_json(draft_pending).expect("parses draft");
    assert_eq!(status.state, PrState::Draft);
    assert_eq!(status.review_decision, ReviewDecision::None);
    assert_eq!(status.checks_state, ChecksState::Pending);
    assert_eq!(status.mergeable, MergeableState::Conflicting);

    let failing_merged = r#"{
        "number": 8,
        "url": "https://github.com/acme/repo/pull/8",
        "headRefName": "bugfix/crash",
        "baseRefName": "main",
        "state": "MERGED",
        "isDraft": false,
        "reviewDecision": "CHANGES_REQUESTED",
        "mergeable": "UNKNOWN",
        "headRefOid": "2222222222222222222222222222222222222222",
        "statusCheckRollup": [
            {"__typename": "CheckRun", "status": "COMPLETED", "conclusion": "FAILURE"},
            {"__typename": "CheckRun", "status": "IN_PROGRESS", "conclusion": ""}
        ]
    }"#;

    let status2 = parse_gh_pr_view_json(failing_merged).expect("parses merged");
    assert_eq!(status2.state, PrState::Merged);
    assert_eq!(status2.review_decision, ReviewDecision::ChangesRequested);
    assert_eq!(status2.checks_state, ChecksState::Failing);
    assert_eq!(status2.mergeable, MergeableState::Unknown);
}

#[test]
fn test_parse_glab_mr_view_json_states() {
    let opened = r#"{
        "iid": 15,
        "web_url": "https://gitlab.com/acme/repo/-/merge_requests/15",
        "source_branch": "feature/oauth",
        "target_branch": "main",
        "state": "opened",
        "draft": false,
        "work_in_progress": false,
        "has_conflicts": false,
        "sha": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "approved": true,
        "head_pipeline": { "status": "success" }
    }"#;

    let status = parse_glab_mr_view_json(opened).expect("parses glab opened");
    assert_eq!(status.number, 15);
    assert_eq!(
        status.url,
        "https://gitlab.com/acme/repo/-/merge_requests/15"
    );
    assert_eq!(status.branch, "feature/oauth");
    assert_eq!(status.base, "main");
    assert_eq!(status.state, PrState::Open);
    assert_eq!(status.review_decision, ReviewDecision::Approved);
    assert_eq!(status.checks_state, ChecksState::Passing);
    assert_eq!(status.mergeable, MergeableState::Mergeable);
    assert_eq!(status.head_sha, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");

    let draft_conflict = r#"{
        "iid": 16,
        "web_url": "https://gitlab.com/acme/repo/-/merge_requests/16",
        "source_branch": "feature/draft",
        "target_branch": "develop",
        "state": "opened",
        "draft": true,
        "has_conflicts": true,
        "sha": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "approved": false,
        "head_pipeline": { "status": "failed" }
    }"#;

    let status2 = parse_glab_mr_view_json(draft_conflict).expect("parses glab draft");
    assert_eq!(status2.state, PrState::Draft);
    assert_eq!(status2.review_decision, ReviewDecision::ReviewRequired);
    assert_eq!(status2.checks_state, ChecksState::Failing);
    assert_eq!(status2.mergeable, MergeableState::Conflicting);

    let merged = r#"{
        "iid": 17,
        "web_url": "https://gitlab.com/acme/repo/-/merge_requests/17",
        "source_branch": "hotfix/sec",
        "target_branch": "main",
        "state": "merged",
        "draft": false,
        "has_conflicts": false,
        "sha": "cccccccccccccccccccccccccccccccccccccccc"
    }"#;

    let status3 = parse_glab_mr_view_json(merged).expect("parses glab merged");
    assert_eq!(status3.state, PrState::Merged);
    assert_eq!(status3.checks_state, ChecksState::None);
    assert_eq!(status3.review_decision, ReviewDecision::None);
}

#[test]
fn test_parse_glab_mr_view_json_null_sha_and_diff_refs() {
    let raw = r#"{
        "iid": 21,
        "web_url": "https://gitlab.com/acme/repo/-/merge_requests/21",
        "source_branch": "feature/null-sha",
        "target_branch": "main",
        "state": "merged",
        "draft": null,
        "work_in_progress": null,
        "has_conflicts": null,
        "sha": null,
        "diff_refs": {
            "head_sha": "deadbeef0123456789abcdef0123456789abcdef"
        },
        "approved": null,
        "head_pipeline": null
    }"#;

    let status = parse_glab_mr_view_json(raw).expect("parses nullable glab json");
    assert_eq!(status.number, 21);
    assert_eq!(status.state, PrState::Merged);
    assert_eq!(status.head_sha, "deadbeef0123456789abcdef0123456789abcdef");
    assert_eq!(status.mergeable, MergeableState::Unknown);
    assert_eq!(status.review_decision, ReviewDecision::None);
    assert_eq!(status.checks_state, ChecksState::None);
}

#[test]
fn test_parse_glab_mr_list_json_selection_priority() {
    assert_eq!(parse_glab_mr_list_json("[]").unwrap(), None);

    let merged_and_closed = r#"[
        {"iid": 5, "web_url": "https://gitlab.com/a/b/-/merge_requests/5", "source_branch": "feature/x", "target_branch": "main", "state": "closed"},
        {"iid": 10, "web_url": "https://gitlab.com/a/b/-/merge_requests/10", "source_branch": "feature/x", "target_branch": "main", "state": "merged", "sha": "aaa"},
        {"iid": 12, "web_url": "https://gitlab.com/a/b/-/merge_requests/12", "source_branch": "feature/x", "target_branch": "main", "state": "merged", "sha": null, "diff_refs": {"head_sha": "bbb"}}
    ]"#;
    let best_merged = parse_glab_mr_list_json(merged_and_closed)
        .unwrap()
        .expect("selects best merged");
    assert_eq!(best_merged.number, 12);
    assert_eq!(best_merged.state, PrState::Merged);
    assert_eq!(best_merged.head_sha, "bbb");

    let open_beats_merged = r#"[
        {"iid": 12, "web_url": "https://gitlab.com/a/b/-/merge_requests/12", "source_branch": "feature/x", "target_branch": "main", "state": "merged"},
        {"iid": 13, "web_url": "https://gitlab.com/a/b/-/merge_requests/13", "source_branch": "feature/x", "target_branch": "main", "state": "opened", "draft": true},
        {"iid": 14, "web_url": "https://gitlab.com/a/b/-/merge_requests/14", "source_branch": "feature/x", "target_branch": "main", "state": "opened", "draft": false}
    ]"#;
    let best_open = parse_glab_mr_list_json(open_beats_merged)
        .unwrap()
        .expect("selects best open");
    assert_eq!(best_open.number, 14);
    assert_eq!(best_open.state, PrState::Open);
}

#[test]
fn test_parse_gh_pr_list_json_selection_priority_and_null_fields() {
    assert_eq!(parse_gh_pr_list_json("[]").unwrap(), None);

    let raw = r#"[
        {"number": 1, "url": "https://github.com/a/b/pull/1", "headRefName": "feature/x", "baseRefName": "main", "state": "CLOSED", "isDraft": null, "headRefOid": null},
        {"number": 3, "url": "https://github.com/a/b/pull/3", "headRefName": "feature/x", "baseRefName": "main", "state": "MERGED", "isDraft": false, "headRefOid": "111"},
        {"number": 5, "url": "https://github.com/a/b/pull/5", "headRefName": "feature/x", "baseRefName": "main", "state": "MERGED", "isDraft": false, "headRefOid": "222"}
    ]"#;
    let best = parse_gh_pr_list_json(raw)
        .unwrap()
        .expect("selects highest merged PR");
    assert_eq!(best.number, 5);
    assert_eq!(best.state, PrState::Merged);
    assert_eq!(best.head_sha, "222");

    let with_draft = r#"[
        {"number": 5, "url": "https://github.com/a/b/pull/5", "headRefName": "feature/x", "baseRefName": "main", "state": "MERGED", "isDraft": false},
        {"number": 6, "url": "https://github.com/a/b/pull/6", "headRefName": "feature/x", "baseRefName": "main", "state": "OPEN", "isDraft": true}
    ]"#;
    let best_draft = parse_gh_pr_list_json(with_draft)
        .unwrap()
        .expect("draft open beats merged");
    assert_eq!(best_draft.number, 6);
    assert_eq!(best_draft.state, PrState::Draft);
}
