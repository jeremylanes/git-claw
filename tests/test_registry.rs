use git_claw::infra::registry::{SlotRecord, SlotRegistry};
use std::fs;
use tempfile::tempdir;

#[test]
fn test_load_empty_registry_when_absent() {
    let dir = tempdir().expect("tempdir");
    let registry_path = dir.path().join("claw/slots.json");

    let registry = SlotRegistry::load_or_empty(&registry_path).expect("loads empty");
    assert_eq!(registry.version, 1);
    assert!(registry.slots.is_empty());
}

#[test]
fn test_save_atomic_and_reload() {
    let dir = tempdir().expect("tempdir");
    let registry_path = dir.path().join("claw/slots.json");

    let mut registry = SlotRegistry::empty();
    registry.slots.push(SlotRecord {
        id: 1,
        name: "feature-auth".to_string(),
        branch_type: "feature".to_string(),
        branch: "feature/feature-auth".to_string(),
        path: "/path/to/worktree".to_string(),
        allocated_at: "1000".to_string(),
        issue_number: None,
        issue_title: None,
        pr_number: None,
    });

    registry
        .save_atomic(&registry_path)
        .expect("saves atomically");

    let loaded = SlotRegistry::load_or_empty(&registry_path).expect("loads saved");
    assert_eq!(loaded.slots.len(), 1);
    assert_eq!(loaded.slots[0].id, 1);
    assert_eq!(loaded.slots[0].name, "feature-auth");
}

#[test]
fn test_auto_gc_purges_deleted_worktrees() {
    let dir = tempdir().expect("tempdir");
    let registry_path = dir.path().join("claw/slots.json");

    let existing_worktree = dir.path().join("worktrees/active");
    fs::create_dir_all(&existing_worktree).expect("creates dir");

    let deleted_worktree = dir.path().join("worktrees/deleted");

    let mut registry = SlotRegistry::empty();
    registry.slots.push(SlotRecord {
        id: 1,
        name: "active".to_string(),
        branch_type: "feature".to_string(),
        branch: "feature/active".to_string(),
        path: existing_worktree.to_string_lossy().to_string(),
        allocated_at: "1000".to_string(),
        issue_number: None,
        issue_title: None,
        pr_number: None,
    });
    registry.slots.push(SlotRecord {
        id: 2,
        name: "stale".to_string(),
        branch_type: "feature".to_string(),
        branch: "feature/stale".to_string(),
        path: deleted_worktree.to_string_lossy().to_string(),
        allocated_at: "1000".to_string(),
        issue_number: None,
        issue_title: None,
        pr_number: None,
    });

    // Run auto-gc without grace period
    let purged = registry
        .auto_gc(&registry_path, None, false)
        .expect("runs auto-gc");

    assert_eq!(purged, 1);
    assert_eq!(registry.slots.len(), 1);
    assert_eq!(registry.slots[0].name, "active");

    // Verify written to disk
    let loaded = SlotRegistry::load_or_empty(&registry_path).expect("loads registry");
    assert_eq!(loaded.slots.len(), 1);
    assert_eq!(loaded.slots[0].name, "active");
}

#[test]
fn test_legacy_slots_json_without_issue_fields_deserializes() {
    let dir = tempdir().expect("tempdir");
    let registry_path = dir.path().join("claw/slots.json");
    fs::create_dir_all(registry_path.parent().unwrap()).expect("create claw dir");

    let legacy_json = r#"{
  "version": 1,
  "slots": [
    {
      "id": 1,
      "name": "legacy-worktree",
      "branch_type": "feature",
      "branch": "feature/legacy-worktree",
      "path": "/tmp/legacy-worktree",
      "allocated_at": "1700000000"
    }
  ]
}"#;
    fs::write(&registry_path, legacy_json).expect("write legacy json");

    let loaded = SlotRegistry::load_or_empty(&registry_path).expect("loads legacy registry");
    assert_eq!(loaded.slots.len(), 1);
    assert_eq!(loaded.slots[0].name, "legacy-worktree");
    assert_eq!(loaded.slots[0].issue_number, None);
    assert_eq!(loaded.slots[0].issue_title, None);
}

#[test]
fn test_slot_record_issue_metadata_roundtrip_and_omits_none() {
    let dir = tempdir().expect("tempdir");
    let registry_path = dir.path().join("claw/slots.json");

    let mut registry = SlotRegistry::empty();
    registry.slots.push(SlotRecord {
        id: 1,
        name: "plain".to_string(),
        branch_type: "feature".to_string(),
        branch: "feature/plain".to_string(),
        path: "/tmp/plain".to_string(),
        allocated_at: "1000".to_string(),
        issue_number: None,
        issue_title: None,
        pr_number: None,
    });
    registry.slots.push(SlotRecord {
        id: 2,
        name: "42-fix-login".to_string(),
        branch_type: "bugfix".to_string(),
        branch: "bugfix/42-fix-login".to_string(),
        path: "/tmp/42-fix-login".to_string(),
        allocated_at: "1001".to_string(),
        issue_number: Some(42),
        issue_title: Some("Fix login crash".to_string()),
        pr_number: None,
    });

    registry.save_atomic(&registry_path).expect("saves atomic");
    let raw = fs::read_to_string(&registry_path).expect("reads raw json");

    // Verify None fields are omitted from serialized JSON for slot 1 while present for slot 2
    let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
    assert!(parsed["slots"][0].get("issue_number").is_none());
    assert!(parsed["slots"][0].get("issue_title").is_none());
    assert_eq!(parsed["slots"][1]["issue_number"], 42);
    assert_eq!(parsed["slots"][1]["issue_title"], "Fix login crash");

    let loaded = SlotRegistry::load_or_empty(&registry_path).expect("reloads registry");
    assert_eq!(loaded.find_by_issue(42).unwrap().id, 2);
    assert!(loaded.find_by_issue(999).is_none());
}

#[test]
fn test_slot_record_pr_number_roundtrip_and_find_by_pr() {
    let dir = tempdir().expect("tempdir");
    let registry_path = dir.path().join("claw/slots.json");

    let mut registry = SlotRegistry::empty();
    registry.slots.push(SlotRecord {
        id: 1,
        name: "plain".to_string(),
        branch_type: "feature".to_string(),
        branch: "feature/plain".to_string(),
        path: "/tmp/plain".to_string(),
        allocated_at: "1000".to_string(),
        issue_number: None,
        issue_title: None,
        pr_number: None,
    });
    registry.slots.push(SlotRecord {
        id: 2,
        name: "pr-21".to_string(),
        branch_type: "pr".to_string(),
        branch: "feature/teammate-fix".to_string(),
        path: "/tmp/pr-21".to_string(),
        allocated_at: "1001".to_string(),
        issue_number: None,
        issue_title: None,
        pr_number: Some(21),
    });

    registry.save_atomic(&registry_path).expect("saves atomic");
    let raw = fs::read_to_string(&registry_path).expect("reads raw json");
    let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
    assert!(parsed["slots"][0].get("pr_number").is_none());
    assert_eq!(parsed["slots"][1]["pr_number"], 21);

    let loaded = SlotRegistry::load_or_empty(&registry_path).expect("reloads registry");
    assert_eq!(loaded.find_by_pr(21).unwrap().id, 2);
    assert!(loaded.find_by_pr(999).is_none());
}
