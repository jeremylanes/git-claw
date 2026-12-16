//! Branch type definitions and kebab-case name validation.

use crate::core::error::BranchError;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Allowed worktree branch types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BranchType {
    Feature,
    Bugfix,
    Hotfix,
    Spike,
}

impl BranchType {
    /// Returns the branch type prefix string.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Feature => "feature",
            Self::Bugfix => "bugfix",
            Self::Hotfix => "hotfix",
            Self::Spike => "spike",
        }
    }

    /// Formats the full Git branch name: `<type>/<name>`.
    pub fn format_branch_name(&self, name: &str) -> Result<String, BranchError> {
        validate_leaf_name(name)?;
        Ok(format!("{}/{}", self.as_str(), name))
    }
}

impl fmt::Display for BranchType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for BranchType {
    type Err = BranchError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "feature" => Ok(Self::Feature),
            "bugfix" => Ok(Self::Bugfix),
            "hotfix" => Ok(Self::Hotfix),
            "spike" => Ok(Self::Spike),
            _ => Err(BranchError::InvalidBranchType(s.to_string())),
        }
    }
}

/// Validates that a leaf worktree name conforms to kebab-case convention.
pub fn validate_leaf_name(name: &str) -> Result<(), BranchError> {
    if name.is_empty() {
        return Err(BranchError::EmptyName);
    }

    if name.starts_with('-') || name.ends_with('-') {
        return Err(BranchError::InvalidKebabCase(name.to_string()));
    }

    let is_valid = name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');

    if !is_valid {
        return Err(BranchError::InvalidKebabCase(name.to_string()));
    }

    Ok(())
}

/// Infers a [`BranchType`] from issue labels (case-insensitive).
///
/// Priority order:
/// 1. Hotfix labels (`hotfix`, `critical`, `security`, `urgent`, `sev0`, `sev1`) -> [`BranchType::Hotfix`]
/// 2. Bugfix labels (`bug`, `defect`, `fix`, `type:bug`, `kind/bug`) -> [`BranchType::Bugfix`]
/// 3. Fallback -> [`BranchType::Feature`]
///
/// # Examples
///
/// ```
/// use git_claw::core::branch::{infer_branch_type_from_labels, BranchType};
///
/// assert_eq!(
///     infer_branch_type_from_labels(&["bug".to_string()]),
///     BranchType::Bugfix
/// );
/// assert_eq!(
///     infer_branch_type_from_labels(&["bug".to_string(), "security".to_string()]),
///     BranchType::Hotfix
/// );
/// assert_eq!(
///     infer_branch_type_from_labels(&["enhancement".to_string()]),
///     BranchType::Feature
/// );
/// ```
pub fn infer_branch_type_from_labels(labels: &[String]) -> BranchType {
    let normalized: Vec<String> = labels
        .iter()
        .map(|l| l.trim().to_ascii_lowercase())
        .collect();

    if normalized.iter().any(|l| {
        matches!(
            l.as_str(),
            "hotfix" | "critical" | "security" | "urgent" | "sev0" | "sev1"
        )
    }) {
        return BranchType::Hotfix;
    }

    if normalized.iter().any(|l| {
        matches!(
            l.as_str(),
            "bug" | "defect" | "fix" | "type:bug" | "kind/bug"
        )
    }) {
        return BranchType::Bugfix;
    }

    BranchType::Feature
}

/// Derives a kebab-case leaf worktree name `<number>-<slug>` from an issue number and title.
///
/// Non-ASCII and non-alphanumeric characters are collapsed into single `-` separators,
/// truncated cleanly to at most 40 characters for the slug portion, and guaranteed to pass
/// [`validate_leaf_name`]. Falls back to `issue-<number>` if the title yields no ASCII
/// alphanumeric characters.
///
/// # Examples
///
/// ```
/// use git_claw::core::branch::{slugify_issue_title, validate_leaf_name};
///
/// let slug = slugify_issue_title(42, "Fix OAuth2 login crash!");
/// assert_eq!(slug, "42-fix-oauth2-login-crash");
/// assert!(validate_leaf_name(&slug).is_ok());
///
/// assert_eq!(slugify_issue_title(7, "!!!"), "issue-7");
/// ```
pub fn slugify_issue_title(number: u64, title: &str) -> String {
    const MAX_SLUG_LEN: usize = 40;

    let mut slug = String::new();
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }

    let trimmed = slug.trim_matches('-');
    let capped = if trimmed.len() > MAX_SLUG_LEN {
        trimmed[..MAX_SLUG_LEN].trim_end_matches('-')
    } else {
        trimmed
    };

    if capped.is_empty() {
        format!("issue-{}", number)
    } else {
        format!("{}-{}", number, capped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_leaf_names() {
        assert!(validate_leaf_name("auth").is_ok());
        assert!(validate_leaf_name("user-profile-v2").is_ok());
        assert!(validate_leaf_name("fix123").is_ok());
    }

    #[test]
    fn test_invalid_leaf_names() {
        assert!(matches!(
            validate_leaf_name(""),
            Err(BranchError::EmptyName)
        ));
        assert!(matches!(
            validate_leaf_name("-leading"),
            Err(BranchError::InvalidKebabCase(_))
        ));
        assert!(matches!(
            validate_leaf_name("trailing-"),
            Err(BranchError::InvalidKebabCase(_))
        ));
        assert!(matches!(
            validate_leaf_name("Uppercase"),
            Err(BranchError::InvalidKebabCase(_))
        ));
        assert!(matches!(
            validate_leaf_name("with_underscore"),
            Err(BranchError::InvalidKebabCase(_))
        ));
    }

    #[test]
    fn test_branch_formatting() {
        assert_eq!(
            BranchType::Feature.format_branch_name("auth").unwrap(),
            "feature/auth"
        );
        assert_eq!(
            BranchType::Bugfix.format_branch_name("null-ptr").unwrap(),
            "bugfix/null-ptr"
        );
    }
}
