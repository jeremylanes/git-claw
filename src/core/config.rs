//! Configuration model and zero-config defaults loader.

use crate::core::error::ConfigError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Expands leading '~/' to the user's home directory.
pub fn expand_home(path: &str) -> String {
    if let Some(stripped) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{}/{}", home.trim_end_matches('/'), stripped);
        }
    }
    path.to_string()
}

/// Returns the default centralized worktree root: `~/.git-claw/worktrees/<repo_name>`.
pub fn default_worktree_root(repo_name: &str) -> String {
    if let Ok(home) = std::env::var("HOME") {
        format!(
            "{}/.git-claw/worktrees/{}",
            home.trim_end_matches('/'),
            repo_name
        )
    } else {
        format!("~/.git-claw/worktrees/{}", repo_name)
    }
}

/// Resolves the global user configuration path.
/// Can be overridden with `GIT_CLAW_GLOBAL_CONFIG` for testing.
pub fn global_config_path() -> Option<PathBuf> {
    std::env::var("GIT_CLAW_GLOBAL_CONFIG")
        .ok()
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".git-claw/config.toml"))
        })
}

/// Cache sharing strategy for worktree dependencies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CacheStrategy {
    #[default]
    Shared,
    Isolated,
}

/// Project-level configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectConfig {
    #[serde(default = "default_main_branch")]
    pub main_branch: String,
    #[serde(default)]
    pub worktree_root: String,
    #[serde(default)]
    pub remote: Option<String>,
    #[serde(default)]
    pub pr_provider: Option<String>,
}

fn default_main_branch() -> String {
    "main".to_string()
}

/// Lifecycle hooks.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HooksConfig {
    pub post_start: Option<String>,
    #[serde(default)]
    pub pre_pr: Option<String>,
    pub pre_finish: Option<String>,
    pub post_finish: Option<String>,
}

/// Cache sharing configuration.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheConfig {
    #[serde(default)]
    pub strategy: CacheStrategy,
    #[serde(default)]
    pub directories: Vec<String>,
}

/// Untracked files duplication configuration.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilesConfig {
    #[serde(default)]
    pub copy: Vec<String>,
}

/// Docker Compose override configuration.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockerConfig {
    #[serde(default)]
    pub compose_file: Option<String>,
    #[serde(default)]
    pub network: Option<String>,
    #[serde(default)]
    pub shared_services: Vec<String>,
}

impl DockerConfig {
    /// Returns true if any Docker configuration option is set.
    pub fn is_enabled(&self) -> bool {
        self.compose_file.is_some() || self.network.is_some() || !self.shared_services.is_empty()
    }
}

/// Environment and runtime version configuration.
///
/// Specifies runtime managers (`pyenv`, `uv`, `venv`), version names,
/// and environment files to propagate into newly created worktrees.
///
/// # Examples
///
/// ```
/// use git_claw::core::config::EnvironmentConfig;
///
/// let env = EnvironmentConfig {
///     r#type: Some("pyenv".to_string()),
///     name: Some("3.12.0".to_string()),
///     copy_files: vec![".python-version".to_string()],
/// };
/// assert_eq!(env.r#type.as_deref(), Some("pyenv"));
/// assert_eq!(env.name.as_deref(), Some("3.12.0"));
/// assert_eq!(env.copy_files.len(), 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EnvironmentConfig {
    #[serde(default)]
    pub r#type: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub copy_files: Vec<String>,
}

/// Strongly-typed configuration parsed from `.git-claw.toml` or `~/.git-claw/config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Config {
    #[serde(default)]
    pub project: Option<ProjectConfig>,
    #[serde(default)]
    pub ports: BTreeMap<String, u16>,
    #[serde(default)]
    pub hooks: HooksConfig,
    #[serde(default)]
    pub cache: CacheConfig,
    #[serde(default)]
    pub files: FilesConfig,
    #[serde(default)]
    pub docker: DockerConfig,
    #[serde(default)]
    pub environment: EnvironmentConfig,
}

impl Config {
    /// Constructs default configuration for a given repository name.
    pub fn default_for_repo(repo_name: &str) -> Self {
        Self {
            project: Some(ProjectConfig {
                main_branch: "main".to_string(),
                worktree_root: default_worktree_root(repo_name),
                remote: None,
                pr_provider: None,
            }),
            ports: BTreeMap::new(),
            hooks: HooksConfig::default(),
            cache: CacheConfig::default(),
            files: FilesConfig::default(),
            docker: DockerConfig::default(),
            environment: EnvironmentConfig::default(),
        }
    }

    /// Returns the configured main branch name.
    pub fn main_branch(&self) -> &str {
        self.project
            .as_ref()
            .map(|p| p.main_branch.as_str())
            .unwrap_or("main")
    }

    /// Returns the configured remote repository name, if specified.
    pub fn remote(&self) -> Option<&str> {
        self.project.as_ref().and_then(|p| p.remote.as_deref())
    }

    /// Returns the configured pull request forge provider override (`"github"` or `"gitlab"`), if specified.
    ///
    /// # Examples
    ///
    /// ```
    /// use git_claw::core::config::Config;
    ///
    /// let cfg = Config::parse_toml_str("[project]\npr_provider = \"github\"\n", "repo").unwrap();
    /// assert_eq!(cfg.pr_provider(), Some("github"));
    /// ```
    pub fn pr_provider(&self) -> Option<&str> {
        self.project.as_ref().and_then(|p| p.pr_provider.as_deref())
    }

    /// Returns the configured worktree root path, falling back to centralized default if empty.
    pub fn worktree_root(&self, repo_name: &str) -> String {
        let raw = self
            .project
            .as_ref()
            .and_then(|p| {
                if p.worktree_root.trim().is_empty() {
                    None
                } else {
                    Some(p.worktree_root.clone())
                }
            })
            .unwrap_or_else(|| default_worktree_root(repo_name));
        expand_home(&raw)
    }

    /// Merges other config on top of self, where non-default fields in other take precedence.
    pub fn merge_with(&mut self, other: Config) {
        if let Some(other_proj) = other.project {
            if let Some(ref mut self_proj) = self.project {
                if !other_proj.main_branch.trim().is_empty() {
                    self_proj.main_branch = other_proj.main_branch;
                }
                if !other_proj.worktree_root.trim().is_empty() {
                    self_proj.worktree_root = other_proj.worktree_root;
                }
                if other_proj.remote.is_some() {
                    self_proj.remote = other_proj.remote;
                }
                if other_proj.pr_provider.is_some() {
                    self_proj.pr_provider = other_proj.pr_provider;
                }
            } else {
                self.project = Some(other_proj);
            }
        }

        for (k, v) in other.ports {
            self.ports.insert(k, v);
        }

        if other.hooks.post_start.is_some() {
            self.hooks.post_start = other.hooks.post_start;
        }
        if other.hooks.pre_pr.is_some() {
            self.hooks.pre_pr = other.hooks.pre_pr;
        }
        if other.hooks.pre_finish.is_some() {
            self.hooks.pre_finish = other.hooks.pre_finish;
        }
        if other.hooks.post_finish.is_some() {
            self.hooks.post_finish = other.hooks.post_finish;
        }

        if other.cache.strategy != CacheStrategy::default() {
            self.cache.strategy = other.cache.strategy;
        }
        if !other.cache.directories.is_empty() {
            self.cache.directories = other.cache.directories;
        }

        if !other.files.copy.is_empty() {
            self.files.copy = other.files.copy;
        }

        if other.docker.compose_file.is_some() {
            self.docker.compose_file = other.docker.compose_file;
        }
        if other.docker.network.is_some() {
            self.docker.network = other.docker.network;
        }
        if !other.docker.shared_services.is_empty() {
            self.docker.shared_services = other.docker.shared_services;
        }

        if other.environment.r#type.is_some() {
            self.environment.r#type = other.environment.r#type;
        }
        if other.environment.name.is_some() {
            self.environment.name = other.environment.name;
        }
        if !other.environment.copy_files.is_empty() {
            self.environment.copy_files = other.environment.copy_files;
        }
    }

    /// Parses a TOML string into `Config`, filling missing fields with defaults.
    pub fn parse_toml_str(toml_str: &str, repo_name: &str) -> Result<Self, ConfigError> {
        let mut parsed: Config = toml::from_str(toml_str).map_err(|e| ConfigError::ParseError {
            message: e.to_string(),
        })?;

        // Ensure project config has deterministic defaults
        if let Some(ref mut project) = parsed.project {
            if project.worktree_root.trim().is_empty() {
                project.worktree_root = default_worktree_root(repo_name);
            }
        } else {
            parsed.project = Some(ProjectConfig {
                main_branch: "main".to_string(),
                worktree_root: default_worktree_root(repo_name),
                remote: None,
                pr_provider: None,
            });
        }

        Ok(parsed)
    }

    /// Loads configuration respecting the two-tier hierarchy:
    /// 1. Hardcoded system defaults.
    /// 2. Merged with global user config (`~/.git-claw/config.toml` or `GIT_CLAW_GLOBAL_CONFIG`).
    /// 3. Merged with local repository config (`path`).
    pub fn load_or_default(path: &Path, repo_name: &str) -> Result<Self, ConfigError> {
        let mut base = Self::default_for_repo(repo_name);

        // 1. Try loading global configuration
        if let Some(global_path) = global_config_path() {
            if global_path.exists() {
                let global_content =
                    std::fs::read_to_string(&global_path).map_err(|e| ConfigError::IoError {
                        path: global_path.to_string_lossy().to_string(),
                        source: e,
                    })?;
                let global_config = Self::parse_toml_str(&global_content, repo_name)?;
                base.merge_with(global_config);
            }
        }

        // 2. Try loading local repository configuration
        if path.exists() {
            let local_content =
                std::fs::read_to_string(path).map_err(|e| ConfigError::IoError {
                    path: path.to_string_lossy().to_string(),
                    source: e,
                })?;
            let local_config = Self::parse_toml_str(&local_content, repo_name)?;
            base.merge_with(local_config);
        }

        Ok(base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_environment_config_parse_toml() {
        let toml_str = r#"
[project]
main_branch = "main"

[environment]
type = "pyenv"
name = "3.11.0"
copy_files = [".python-version", ".nvmrc"]
"#;
        let config = Config::parse_toml_str(toml_str, "test-repo").expect("parses toml");
        assert_eq!(config.environment.r#type.as_deref(), Some("pyenv"));
        assert_eq!(config.environment.name.as_deref(), Some("3.11.0"));
        assert_eq!(
            config.environment.copy_files,
            vec![".python-version".to_string(), ".nvmrc".to_string()]
        );
    }

    #[test]
    fn test_environment_config_merge_with() {
        let mut base = Config::default_for_repo("test-repo");
        assert_eq!(base.environment.r#type, None);
        assert_eq!(base.environment.name, None);
        assert!(base.environment.copy_files.is_empty());

        let mut override_cfg = Config::default_for_repo("test-repo");
        override_cfg.environment.r#type = Some("uv".to_string());
        override_cfg.environment.name = Some("custom-env".to_string());
        override_cfg.environment.copy_files = vec![".envrc".to_string()];

        base.merge_with(override_cfg);

        assert_eq!(base.environment.r#type.as_deref(), Some("uv"));
        assert_eq!(base.environment.name.as_deref(), Some("custom-env"));
        assert_eq!(base.environment.copy_files, vec![".envrc".to_string()]);
    }

    #[test]
    fn test_pr_config_parse_toml() {
        let toml_str = r#"
[project]
main_branch = "main"
pr_provider = "gitlab"

[hooks]
pre_pr = "cargo clippy -- -D warnings"
"#;
        let config = Config::parse_toml_str(toml_str, "test-repo").expect("parses toml");
        assert_eq!(config.pr_provider(), Some("gitlab"));
        assert_eq!(
            config.hooks.pre_pr.as_deref(),
            Some("cargo clippy -- -D warnings")
        );
    }

    #[test]
    fn test_pr_config_merge_with() {
        let mut base = Config::default_for_repo("test-repo");
        assert_eq!(base.pr_provider(), None);
        assert_eq!(base.hooks.pre_pr, None);

        let global = Config::parse_toml_str(
            r#"
[project]
pr_provider = "github"

[hooks]
pre_pr = "cargo test"
"#,
            "test-repo",
        )
        .expect("parses global");
        base.merge_with(global);
        assert_eq!(base.pr_provider(), Some("github"));
        assert_eq!(base.hooks.pre_pr.as_deref(), Some("cargo test"));

        let local = Config::parse_toml_str(
            r#"
[project]
pr_provider = "gitlab"

[hooks]
pre_pr = "cargo test --all"
"#,
            "test-repo",
        )
        .expect("parses local");
        base.merge_with(local);
        assert_eq!(base.pr_provider(), Some("gitlab"));
        assert_eq!(base.hooks.pre_pr.as_deref(), Some("cargo test --all"));
    }
}
