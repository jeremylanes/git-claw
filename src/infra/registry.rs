//! Slot registry persistence in `<git-common-dir>/claw/slots.json` and auto-GC.

use crate::infra::error::RegistryError;
use crate::infra::git::git_worktree_prune;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Single allocated slot record.
///
/// # Examples
///
/// ```
/// use git_claw::infra::registry::SlotRecord;
///
/// let record = SlotRecord {
///     id: 1,
///     name: "42-fix-login".to_string(),
///     branch_type: "bugfix".to_string(),
///     branch: "bugfix/42-fix-login".to_string(),
///     path: "/tmp/wt/42-fix-login".to_string(),
///     allocated_at: "1700000000".to_string(),
///     issue_number: Some(42),
///     issue_title: Some("Fix login".to_string()),
///     pr_number: None,
/// };
/// assert_eq!(record.issue_number, Some(42));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotRecord {
    pub id: u32,
    pub name: String,
    pub branch_type: String,
    pub branch: String,
    pub path: String,
    pub allocated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue_number: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr_number: Option<u64>,
}

/// Root JSON object of `slots.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotRegistry {
    pub version: u32,
    pub slots: Vec<SlotRecord>,
}

impl SlotRegistry {
    pub const CURRENT_VERSION: u32 = 1;
    pub const CREATION_GRACE_PERIOD: Duration = Duration::from_secs(30);

    /// Creates an empty registry with version 1.
    pub fn empty() -> Self {
        Self {
            version: Self::CURRENT_VERSION,
            slots: Vec::new(),
        }
    }

    /// Loads registry from path, or returns an empty registry if the file does not exist.
    pub fn load_or_empty(path: &Path) -> Result<Self, RegistryError> {
        if !path.exists() {
            return Ok(Self::empty());
        }

        let content = fs::read_to_string(path).map_err(|e| RegistryError::IoError {
            path: path.to_string_lossy().to_string(),
            source: e,
        })?;

        let registry: SlotRegistry =
            serde_json::from_str(&content).map_err(|e| RegistryError::JsonError {
                path: path.to_string_lossy().to_string(),
                source: e,
            })?;

        Ok(registry)
    }

    /// Saves the registry atomically to disk using a temporary file and rename.
    pub fn save_atomic(&self, path: &Path) -> Result<(), RegistryError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| RegistryError::IoError {
                path: parent.to_string_lossy().to_string(),
                source: e,
            })?;
        }

        let tmp_path = format!("{}.tmp.{}", path.display(), std::process::id());
        let tmp_path = PathBuf::from(tmp_path);

        let json = serde_json::to_string_pretty(self).map_err(|e| RegistryError::JsonError {
            path: path.to_string_lossy().to_string(),
            source: e,
        })?;

        let mut file = File::create(&tmp_path).map_err(|e| RegistryError::IoError {
            path: tmp_path.to_string_lossy().to_string(),
            source: e,
        })?;

        file.write_all(json.as_bytes())
            .map_err(|e| RegistryError::IoError {
                path: tmp_path.to_string_lossy().to_string(),
                source: e,
            })?;

        file.sync_all().map_err(|e| RegistryError::IoError {
            path: tmp_path.to_string_lossy().to_string(),
            source: e,
        })?;

        fs::rename(&tmp_path, path).map_err(|e| RegistryError::IoError {
            path: path.to_string_lossy().to_string(),
            source: e,
        })?;

        Ok(())
    }

    /// Finds a slot by ID.
    pub fn find_by_id(&self, id: u32) -> Option<&SlotRecord> {
        self.slots.iter().find(|s| s.id == id)
    }

    /// Finds a mutable slot record by ID.
    ///
    /// # Examples
    ///
    /// ```
    /// use git_claw::infra::registry::{SlotRecord, SlotRegistry};
    ///
    /// let mut registry = SlotRegistry::empty();
    /// registry.slots.push(SlotRecord {
    ///     id: 1,
    ///     name: "demo".to_string(),
    ///     branch_type: "feature".to_string(),
    ///     branch: "feature/demo".to_string(),
    ///     path: "/tmp/demo".to_string(),
    ///     allocated_at: "1000".to_string(),
    ///     issue_number: None,
    ///     issue_title: None,
    ///     pr_number: None,
    /// });
    /// if let Some(slot) = registry.find_by_id_mut(1) {
    ///     slot.issue_number = Some(7);
    /// }
    /// assert_eq!(registry.find_by_id(1).unwrap().issue_number, Some(7));
    /// ```
    pub fn find_by_id_mut(&mut self, id: u32) -> Option<&mut SlotRecord> {
        self.slots.iter_mut().find(|s| s.id == id)
    }

    /// Finds a slot by leaf name.
    pub fn find_by_name(&self, name: &str) -> Option<&SlotRecord> {
        self.slots.iter().find(|s| s.name == name)
    }

    /// Finds a slot linked to a forge issue number.
    ///
    /// # Examples
    ///
    /// ```
    /// use git_claw::infra::registry::{SlotRecord, SlotRegistry};
    ///
    /// let mut registry = SlotRegistry::empty();
    /// registry.slots.push(SlotRecord {
    ///     id: 1,
    ///     name: "42-fix-login".to_string(),
    ///     branch_type: "bugfix".to_string(),
    ///     branch: "bugfix/42-fix-login".to_string(),
    ///     path: "/tmp/42-fix-login".to_string(),
    ///     allocated_at: "1000".to_string(),
    ///     issue_number: Some(42),
    ///     issue_title: Some("Fix login".to_string()),
    ///     pr_number: None,
    /// });
    /// assert_eq!(registry.find_by_issue(42).unwrap().id, 1);
    /// assert!(registry.find_by_issue(99).is_none());
    /// ```
    pub fn find_by_issue(&self, issue_number: u64) -> Option<&SlotRecord> {
        self.slots
            .iter()
            .find(|s| s.issue_number == Some(issue_number))
    }

    /// Finds a slot linked to a forge Pull Request / Merge Request number.
    ///
    /// # Examples
    ///
    /// ```
    /// use git_claw::infra::registry::{SlotRecord, SlotRegistry};
    ///
    /// let mut registry = SlotRegistry::empty();
    /// registry.slots.push(SlotRecord {
    ///     id: 1,
    ///     name: "pr-21".to_string(),
    ///     branch_type: "pr".to_string(),
    ///     branch: "feature/review-me".to_string(),
    ///     path: "/tmp/pr-21".to_string(),
    ///     allocated_at: "1000".to_string(),
    ///     issue_number: None,
    ///     issue_title: None,
    ///     pr_number: Some(21),
    /// });
    /// assert_eq!(registry.find_by_pr(21).unwrap().id, 1);
    /// assert!(registry.find_by_pr(99).is_none());
    /// ```
    pub fn find_by_pr(&self, pr_number: u64) -> Option<&SlotRecord> {
        self.slots.iter().find(|s| s.pr_number == Some(pr_number))
    }

    /// Returns all currently occupied Slot IDs.
    pub fn occupied_ids(&self) -> Vec<u32> {
        self.slots.iter().map(|s| s.id).collect()
    }

    /// Removes a slot by leaf name, returning true if removed.
    pub fn remove_by_name(&mut self, name: &str) -> bool {
        let initial_len = self.slots.len();
        self.slots.retain(|s| s.name != name);
        self.slots.len() < initial_len
    }

    /// Removes a slot by ID, returning true if removed.
    pub fn remove_by_id(&mut self, id: u32) -> bool {
        let initial_len = self.slots.len();
        self.slots.retain(|s| s.id != id);
        self.slots.len() < initial_len
    }

    /// Auto-GC: inspects recorded worktrees, removes entries whose directory does not exist on disk
    /// (ignoring records within the grace period), saves the registry atomically, and invokes git worktree prune.
    pub fn auto_gc(
        &mut self,
        registry_path: &Path,
        repo_root: Option<&Path>,
        respect_grace_period: bool,
    ) -> Result<usize, RegistryError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let initial_count = self.slots.len();
        self.slots.retain(|slot| {
            let path = Path::new(&slot.path);
            if path.exists() {
                return true;
            }

            if respect_grace_period {
                if let Ok(ts) = slot.allocated_at.parse::<u64>() {
                    if now.saturating_sub(ts) < Self::CREATION_GRACE_PERIOD.as_secs() {
                        return true;
                    }
                }
            }

            false
        });

        let purged = initial_count - self.slots.len();
        if purged > 0 {
            self.save_atomic(registry_path)?;
            let _ = git_worktree_prune(repo_root);
        }

        Ok(purged)
    }
}
