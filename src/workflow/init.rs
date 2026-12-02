//! Project initialization workflow (`git claw init`).
//!
//! Scans repository for environment files, compose files, and port variables,
//! and generates a tailored `.git-claw.toml`.

use crate::cli::output::{print_success, InitSummary};
use crate::core::config::{DockerConfig, EnvironmentConfig};
use crate::infra::docker::parse_compose_services;
use crate::infra::git::{git_detect_default_branch, resolve_toplevel};
use crate::workflow::error::WorkflowError;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

/// Options for repository initialization.
pub struct InitOptions<'a> {
    pub yes: bool,
    pub repo_root: Option<&'a Path>,
}

/// Recursively scans directory up to depth 3 for `.env` files.
fn scan_env_files(root: &Path) -> Vec<String> {
    let mut results = Vec::new();

    fn visit_dirs(root: &Path, dir: &Path, depth: usize, results: &mut Vec<String>) {
        if depth > 3 {
            return;
        }
        let entries = match fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => return,
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let file_name = entry.file_name();
            let name_str = file_name.to_string_lossy();

            if name_str.starts_with('.') && name_str != ".env" {
                continue;
            }
            if name_str == "target" || name_str == "node_modules" || name_str == "vendor" {
                continue;
            }

            if path.is_dir() {
                if name_str == "media" || name_str == "uploads" || name_str == "storage" {
                    if let Ok(rel) = path.strip_prefix(root) {
                        results.push(rel.to_string_lossy().to_string());
                    }
                } else {
                    visit_dirs(root, &path, depth + 1, results);
                }
            } else if path.is_file() && (name_str == ".env" || name_str.ends_with(".env")) {
                if let Ok(rel) = path.strip_prefix(root) {
                    results.push(rel.to_string_lossy().to_string());
                }
            }
        }
    }

    visit_dirs(root, root, 0, &mut results);
    results.sort();
    results
}

/// Scans for standard Compose file locations.
fn scan_compose_file(root: &Path) -> Option<String> {
    let candidates = [
        "docker-compose.yml",
        "docker-compose.yaml",
        "compose.yml",
        "compose.yaml",
        "deploy/docker-compose.yml",
        "docker/docker-compose.yml",
    ];

    for c in &candidates {
        if root.join(c).is_file() {
            return Some((*c).to_string());
        }
    }
    None
}

/// Returns true if a key name is a client connection port to a database/message broker/mail service,
/// which must NOT be shifted by slot offsets.
fn is_client_service_port(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    upper.contains("DATABASE")
        || upper.contains("DB_")
        || upper.starts_with("DB")
        || upper.contains("POSTGRES")
        || upper.contains("PGPORT")
        || upper.contains("MYSQL")
        || upper.contains("MARIADB")
        || upper.contains("MONGO")
        || upper.contains("REDIS")
        || upper.contains("EMAIL")
        || upper.contains("SMTP")
        || upper.contains("MAIL")
        || upper.contains("AMQP")
        || upper.contains("RABBITMQ")
}

/// Extracts port definitions from `.env` files.
fn extract_ports_from_env_files(root: &Path, env_files: &[String]) -> BTreeMap<String, u16> {
    let mut ports = BTreeMap::new();

    for rel_path in env_files {
        let full_path = root.join(rel_path);
        let content = match fs::read_to_string(&full_path) {
            Ok(c) => c,
            Err(_) => continue,
        };

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }

            if let Some((key, val)) = trimmed.split_once('=') {
                let key = key.trim();
                let val = val.trim().trim_matches(|c| c == '\'' || c == '"');

                if (key == "PORT" || key.contains("PORT")) && !is_client_service_port(key) {
                    if let Ok(port) = val.parse::<u16>() {
                        if port > 0 {
                            ports.insert(key.to_string(), port);
                        }
                    }
                }
            }
        }
    }

    ports
}

/// Scans Compose file for shared services and port definitions.
fn scan_compose_details(
    root: &Path,
    compose_file: &str,
    ports: &mut BTreeMap<String, u16>,
) -> DockerConfig {
    let mut docker = DockerConfig {
        compose_file: Some(compose_file.to_string()),
        network: None,
        shared_services: Vec::new(),
    };

    let content = match fs::read_to_string(root.join(compose_file)) {
        Ok(c) => c,
        Err(_) => return docker,
    };

    let services = parse_compose_services(&content);
    let common_shared = [
        "postgres",
        "postgresql",
        "db",
        "database",
        "redis",
        "mysql",
        "mariadb",
        "mongo",
        "mongodb",
        "rabbitmq",
    ];

    for svc in services {
        if common_shared.contains(&svc.name.as_str()) {
            docker.shared_services.push(svc.name);
        }
    }

    // Scan for port interpolation syntax in compose: ${PORT_VAR:-8000}
    for line in content.lines() {
        if let Some(start_idx) = line.find("${") {
            let rest = &line[start_idx + 2..];
            if let Some(end_idx) = rest.find('}') {
                let var_expr = &rest[..end_idx];
                if let Some((var_name, default_val)) = var_expr.split_once(":-") {
                    if (var_name == "PORT" || var_name.contains("PORT"))
                        && !is_client_service_port(var_name)
                        && !ports.contains_key(var_name)
                    {
                        if let Ok(port) = default_val.parse::<u16>() {
                            ports.insert(var_name.to_string(), port);
                        }
                    }
                }
            }
        }
    }

    docker.network = scan_compose_network(&content);

    docker
}

/// Scans Compose file for defined network name.
fn scan_compose_network(content: &str) -> Option<String> {
    let mut in_networks = false;
    let mut networks_indent = 0;
    let mut current_net: Option<String> = None;
    let mut net_indent_level: Option<usize> = None;

    for line in content.lines() {
        let trimmed_end = line.trim_end();
        if trimmed_end.is_empty() || trimmed_end.trim_start().starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let trimmed = trimmed_end.trim();

        if !in_networks {
            if trimmed == "networks:" || trimmed.starts_with("networks:") {
                in_networks = true;
                networks_indent = indent;
            }
            continue;
        }

        if indent <= networks_indent && !trimmed.is_empty() {
            break;
        }

        if let Some(expected_level) = net_indent_level {
            if indent == expected_level && trimmed.ends_with(':') {
                if let Some(net) = current_net {
                    if net != "default" {
                        return Some(net);
                    }
                }
                let name = trimmed
                    .trim_end_matches(':')
                    .trim()
                    .trim_matches(|c| c == '\'' || c == '"');
                current_net = Some(name.to_string());
                continue;
            } else if indent > expected_level {
                if let Some(stripped) = trimmed.strip_prefix("name:") {
                    let val = stripped.trim().trim_matches(|c| c == '\'' || c == '"');
                    if !val.is_empty() {
                        return Some(val.to_string());
                    }
                }
                continue;
            }
        }

        if indent > networks_indent && trimmed.ends_with(':') {
            net_indent_level = Some(indent);
            let name = trimmed
                .trim_end_matches(':')
                .trim()
                .trim_matches(|c| c == '\'' || c == '"');
            current_net = Some(name.to_string());
        }
    }

    if let Some(net) = current_net {
        if net != "default" {
            return Some(net);
        }
    }

    None
}

/// Directories skipped during repository scanning for framework ports.
const SKIP_SCAN_DIRS: &[&str] = &[
    "target",
    "node_modules",
    ".venv",
    "venv",
    "vendor",
    ".git",
    ".ruff_cache",
    ".idea",
    "__pycache__",
];

/// Common first-level monorepo subdirectories scanned for runtime environment files.
const MONOREPO_ENV_DIRS: &[&str] = &["backend", "api", "server", "app", "web", "frontend"];

/// Scans a shell/script file for `${PORT:-<digits>}` or `${APP_PORT:-<digits>}` defaults.
fn extract_script_default_ports(content: &str, ports: &mut BTreeMap<String, u16>) {
    for line in content.lines() {
        let mut slice = line;
        while let Some(start_idx) = slice.find("${") {
            let after_start = &slice[start_idx + 2..];
            let Some(end_idx) = after_start.find('}') else {
                break;
            };
            let expr = &after_start[..end_idx];
            if let Some((var_name, default_val)) = expr.split_once(":-") {
                let var_name = var_name.trim();
                let default_val = default_val.trim();
                if matches!(var_name, "PORT" | "APP_PORT") && !ports.contains_key(var_name) {
                    if let Ok(port) = default_val.parse::<u16>() {
                        if port > 0 {
                            ports.insert(var_name.to_string(), port);
                        }
                    }
                }
            }
            slice = &after_start[end_idx + 1..];
        }
    }
}

/// Scans `bin/` and `<subdir>/bin/` (up to depth 2) for script port defaults.
fn scan_bin_script_ports(root: &Path, ports: &mut BTreeMap<String, u16>) {
    let mut bin_dirs = Vec::new();
    let root_bin = root.join("bin");
    if root_bin.is_dir() {
        bin_dirs.push(root_bin);
    }

    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with('.') || SKIP_SCAN_DIRS.contains(&name_str.as_ref()) {
                continue;
            }
            let sub_bin = path.join("bin");
            if sub_bin.is_dir() {
                bin_dirs.push(sub_bin);
            }
        }
    }

    bin_dirs.sort();
    for bin_dir in bin_dirs {
        let Ok(entries) = fs::read_dir(bin_dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        files.sort();
        for file in files {
            if let Ok(content) = fs::read_to_string(&file) {
                extract_script_default_ports(&content, ports);
            }
        }
    }
}

/// Infers default application ports from framework files and `bin/` scripts up to depth 3.
///
/// Detects:
/// - `${PORT:-<digits>}` and `${APP_PORT:-<digits>}` in `bin/` or `<subdir>/bin/` scripts.
/// - Django (`manage.py`) -> `PORT = 8000`.
/// - Vite (`vite.config.*`) -> `VITE_PORT = 5173`.
/// - Rails (`bin/rails`) or Node (`package.json`) -> `PORT = 3000`.
///
/// # Examples
///
/// ```
/// use git_claw::workflow::init::scan_framework_ports;
/// use tempfile::tempdir;
/// use std::fs;
///
/// let dir = tempdir().unwrap();
/// fs::create_dir_all(dir.path().join("backend/src")).unwrap();
/// fs::write(dir.path().join("backend/src/manage.py"), "").unwrap();
/// let ports = scan_framework_ports(dir.path());
/// assert_eq!(ports.get("PORT"), Some(&8000));
/// ```
pub fn scan_framework_ports(root: &Path) -> BTreeMap<String, u16> {
    let mut ports = BTreeMap::new();
    scan_bin_script_ports(root, &mut ports);

    #[derive(Default)]
    struct Signals {
        has_manage_py: bool,
        has_vite_config: bool,
        has_node_or_rails: bool,
    }

    fn visit(dir: &Path, depth: usize, signals: &mut Signals) {
        if depth > 3 {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let parent_is_bin = dir
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n == "bin")
            .unwrap_or(false);

        for entry in entries.flatten() {
            let path = entry.path();
            let file_name = entry.file_name();
            let name_str = file_name.to_string_lossy();

            if path.is_dir() {
                if name_str.starts_with('.') || SKIP_SCAN_DIRS.contains(&name_str.as_ref()) {
                    continue;
                }
                visit(&path, depth + 1, signals);
            } else if path.is_file() {
                if name_str == "manage.py" {
                    signals.has_manage_py = true;
                } else if name_str.starts_with("vite.config.") {
                    signals.has_vite_config = true;
                } else if name_str == "package.json" || (parent_is_bin && name_str == "rails") {
                    signals.has_node_or_rails = true;
                }
            }
        }
    }

    let mut signals = Signals::default();
    visit(root, 0, &mut signals);

    let has_django_or_app_port = |map: &BTreeMap<String, u16>| {
        map.contains_key("PORT")
            || map.contains_key("APP_PORT")
            || map.contains_key("WEB_PORT")
            || map.contains_key("DJANGO_PORT")
    };

    if signals.has_manage_py && !has_django_or_app_port(&ports) {
        ports.insert("PORT".to_string(), 8000);
    }

    if signals.has_vite_config && !ports.contains_key("VITE_PORT") {
        ports.insert("VITE_PORT".to_string(), 5173);
    }

    let has_generic_port = |map: &BTreeMap<String, u16>| {
        map.contains_key("PORT") || map.contains_key("APP_PORT") || map.contains_key("WEB_PORT")
    };

    if signals.has_node_or_rails && !has_generic_port(&ports) {
        ports.insert("PORT".to_string(), 3000);
    }

    ports
}

/// Scans repository root (and common monorepo subdirectories) for runtime environments
/// (`pyenv`, `uv`, `venv`), version files, and cache directories to share.
///
/// Returns detected `EnvironmentConfig` and an optional cache directory path to share
/// (e.g. `".venv"` or `"backend/.venv"`).
///
/// # Examples
///
/// ```
/// use git_claw::workflow::init::scan_environment;
/// use tempfile::tempdir;
/// use std::fs;
///
/// let dir = tempdir().unwrap();
/// fs::write(dir.path().join(".python-version"), "3.12.0\n").unwrap();
/// let (env, cache_dir) = scan_environment(dir.path());
/// assert_eq!(env.r#type.as_deref(), Some("pyenv"));
/// assert_eq!(env.name.as_deref(), Some("3.12.0"));
/// assert!(env.copy_files.contains(&".python-version".to_string()));
/// assert_eq!(cache_dir, None);
/// ```
pub fn scan_environment(root: &Path) -> (EnvironmentConfig, Option<String>) {
    let mut env = EnvironmentConfig::default();

    let py_version_file = root.join(".python-version");
    if py_version_file.is_file() {
        env.r#type = Some("pyenv".to_string());
        if let Ok(content) = fs::read_to_string(&py_version_file) {
            let trimmed = content.trim();
            if !trimmed.is_empty() {
                env.name = Some(trimmed.to_string());
            }
        }
    } else if root.join("uv.lock").is_file() {
        env.r#type = Some("uv".to_string());
    } else if root.join(".venv").is_dir() {
        env.r#type = Some("venv".to_string());
    }

    let standard_files = [".python-version", ".node-version", ".nvmrc", ".envrc"];
    for file in &standard_files {
        if root.join(file).is_file() {
            env.copy_files.push((*file).to_string());
        }
    }

    let mut cache_dir = if env.r#type.as_deref() != Some("pyenv") && root.join(".venv").is_dir() {
        Some(".venv".to_string())
    } else {
        None
    };

    for subdir in MONOREPO_ENV_DIRS {
        let sub_path = root.join(subdir);
        if !sub_path.is_dir() {
            continue;
        }

        if env.r#type.is_none() {
            let sub_py = sub_path.join(".python-version");
            if sub_py.is_file() {
                env.r#type = Some("pyenv".to_string());
                if let Ok(content) = fs::read_to_string(&sub_py) {
                    let trimmed = content.trim();
                    if !trimmed.is_empty() {
                        env.name = Some(trimmed.to_string());
                    }
                }
            } else if sub_path.join("uv.lock").is_file() {
                env.r#type = Some("uv".to_string());
            } else if sub_path.join(".venv").is_dir() {
                env.r#type = Some("venv".to_string());
            }
        }

        for file in &standard_files {
            if sub_path.join(file).is_file() {
                let rel = format!("{}/{}", subdir, file);
                if !env.copy_files.contains(&rel) {
                    env.copy_files.push(rel);
                }
            }
        }

        if cache_dir.is_none()
            && env.r#type.as_deref() != Some("pyenv")
            && sub_path.join(".venv").is_dir()
        {
            cache_dir = Some(format!("{}/.venv", subdir));
        }
    }

    (env, cache_dir)
}

/// Generates tailored `.git-claw.toml` content.
///
/// # Examples
///
/// ```
/// use git_claw::workflow::init::generate_init_toml;
/// use git_claw::core::config::{DockerConfig, EnvironmentConfig};
/// use std::collections::BTreeMap;
///
/// let docker = DockerConfig::default();
/// let env = EnvironmentConfig {
///     r#type: Some("pyenv".to_string()),
///     name: Some("3.12.0".to_string()),
///     copy_files: vec![".python-version".to_string()],
/// };
/// let cache = vec![".venv".to_string()];
/// let toml = generate_init_toml("main", &BTreeMap::new(), &[], &docker, &env, &cache);
/// assert!(toml.contains("[environment]"));
/// assert!(toml.contains("type = \"pyenv\""));
/// assert!(toml.contains("[cache]"));
/// ```
pub fn generate_init_toml(
    main_branch: &str,
    ports: &BTreeMap<String, u16>,
    files: &[String],
    docker: &DockerConfig,
    environment: &EnvironmentConfig,
    cache_dirs: &[String],
) -> String {
    let mut toml = String::new();
    toml.push_str("[project]\n");
    toml.push_str(&format!("main_branch = \"{}\"\n", main_branch));

    if !ports.is_empty() {
        toml.push_str("\n[ports]\n");
        for (k, v) in ports {
            toml.push_str(&format!("{} = {}\n", k, v));
        }
    }

    if !files.is_empty() {
        toml.push_str("\n[files]\n");
        toml.push_str("copy = [\n");
        for f in files {
            toml.push_str(&format!("    \"{}\",\n", f));
        }
        toml.push_str("]\n");
    }

    let has_env = environment.r#type.is_some()
        || environment.name.is_some()
        || !environment.copy_files.is_empty();

    if has_env {
        toml.push_str("\n[environment]\n");
        if let Some(ref t) = environment.r#type {
            toml.push_str(&format!("type = \"{}\"\n", t));
        }
        if let Some(ref n) = environment.name {
            toml.push_str(&format!("name = \"{}\"\n", n));
        }
        if !environment.copy_files.is_empty() {
            let files_str = environment
                .copy_files
                .iter()
                .map(|f| format!("\"{}\"", f))
                .collect::<Vec<_>>()
                .join(", ");
            toml.push_str(&format!("copy_files = [{}]\n", files_str));
        }
    }

    if !cache_dirs.is_empty() {
        toml.push_str("\n[cache]\n");
        toml.push_str("directories = [\n");
        for d in cache_dirs {
            toml.push_str(&format!("    \"{}\",\n", d));
        }
        toml.push_str("]\n");
    }

    if docker.is_enabled() {
        toml.push_str("\n[docker]\n");
        if let Some(ref cf) = docker.compose_file {
            toml.push_str(&format!("compose_file = \"{}\"\n", cf));
        }
        if let Some(ref net) = docker.network {
            toml.push_str(&format!("network = \"{}\"\n", net));
        }
        if !docker.shared_services.is_empty() {
            let svcs = docker
                .shared_services
                .iter()
                .map(|s| format!("\"{}\"", s))
                .collect::<Vec<_>>()
                .join(", ");
            toml.push_str(&format!("shared_services = [{}]\n", svcs));
        }
    }

    toml
}

fn prompt_yes_no<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    prompt: &str,
    default_yes: bool,
) -> Result<bool, WorkflowError> {
    writer.write_all(prompt.as_bytes())?;
    writer.flush()?;

    let mut input = String::new();
    let bytes = reader.read_line(&mut input)?;
    if bytes == 0 {
        return Ok(false);
    }

    let normalized = input.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return Ok(default_yes);
    }
    Ok(matches!(normalized.as_str(), "y" | "yes"))
}

fn prompt_with_default<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    prompt: &str,
    default_value: &str,
) -> Result<String, WorkflowError> {
    writer.write_all(prompt.as_bytes())?;
    writer.flush()?;

    let mut input = String::new();
    let bytes = reader.read_line(&mut input)?;
    if bytes == 0 {
        return Ok(default_value.to_string());
    }

    let trimmed = input.trim();
    if trimmed.is_empty() {
        Ok(default_value.to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

fn write_init_preview<W: Write>(
    writer: &mut W,
    main_branch: &str,
    ports: &BTreeMap<String, u16>,
    env_files: &[String],
    environment: &EnvironmentConfig,
    cache_dirs: &[String],
    docker: &DockerConfig,
) -> Result<(), WorkflowError> {
    let ports_summary = if ports.is_empty() {
        "none".to_string()
    } else {
        ports
            .iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let files_summary = if env_files.is_empty() {
        "none".to_string()
    } else {
        env_files.join(", ")
    };
    let env_summary = match (&environment.r#type, &environment.name) {
        (Some(t), Some(n)) => format!("{} ({})", t, n),
        (Some(t), None) => t.clone(),
        (None, Some(n)) => n.clone(),
        (None, None) => "none".to_string(),
    };
    let cache_summary = if cache_dirs.is_empty() {
        "none".to_string()
    } else {
        cache_dirs.join(", ")
    };
    let compose_summary = docker.compose_file.as_deref().unwrap_or("none");

    writeln!(writer, "Detected configuration:")?;
    writeln!(writer, "  Main branch: {}", main_branch)?;
    writeln!(writer, "  Ports: {}", ports_summary)?;
    writeln!(writer, "  Copy files: {}", files_summary)?;
    writeln!(writer, "  Environment: {}", env_summary)?;
    writeln!(writer, "  Cache directories: {}", cache_summary)?;
    writeln!(writer, "  Docker compose: {}", compose_summary)?;
    Ok(())
}

/// Runs repository initialization using explicit reader and writer streams for interactive prompts.
///
/// When `options.yes` is `false`, guards against silently overwriting an existing `.git-claw.toml`,
/// prompts for the main branch name, displays detected settings, and asks final confirmation.
/// When `options.yes` is `true`, reads zero bytes from `reader` and writes `.git-claw.toml` directly.
///
/// # Examples
///
/// ```no_run
/// use git_claw::workflow::init::{run_init_workflow_with_io, InitOptions};
/// use std::io::Cursor;
/// use tempfile::tempdir;
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let dir = tempdir().unwrap();
/// let mut input = Cursor::new(b"main\ny\n");
/// let mut output = Vec::new();
/// let summary = run_init_workflow_with_io(
///     InitOptions { yes: false, repo_root: Some(dir.path()) },
///     &mut input,
///     &mut output,
/// )?;
/// assert_eq!(summary.main_branch, "main");
/// # Ok(())
/// # }
/// ```
pub fn run_init_workflow_with_io<R: BufRead, W: Write>(
    options: InitOptions<'_>,
    reader: &mut R,
    writer: &mut W,
) -> Result<InitSummary, WorkflowError> {
    let root = resolve_toplevel(options.repo_root)?;
    let target = root.join(".git-claw.toml");
    let detected_branch = git_detect_default_branch(&root);

    let main_branch = if options.yes {
        detected_branch
    } else {
        if target.exists()
            && !prompt_yes_no(
                reader,
                writer,
                ".git-claw.toml already exists. Overwrite? [y/N]: ",
                false,
            )?
        {
            return Err(WorkflowError::ExecutionFailed(
                "Initialization aborted: existing .git-claw.toml was not overwritten".to_string(),
            ));
        }

        prompt_with_default(
            reader,
            writer,
            &format!("Main branch [{}]: ", detected_branch),
            &detected_branch,
        )?
    };

    let env_files = scan_env_files(&root);
    let mut ports = extract_ports_from_env_files(&root, &env_files);

    let (environment, cache_dir) = scan_environment(&root);
    let cache_dirs = cache_dir.map(|c| vec![c]).unwrap_or_default();

    let docker = if let Some(compose_file) = scan_compose_file(&root) {
        scan_compose_details(&root, &compose_file, &mut ports)
    } else {
        DockerConfig::default()
    };

    // Merge framework default ports without overwriting any explicit .env or Compose ports
    let framework_ports = scan_framework_ports(&root);
    let has_primary_port = ports.contains_key("PORT")
        || ports.contains_key("APP_PORT")
        || ports.contains_key("WEB_PORT")
        || ports.contains_key("DJANGO_PORT");
    for (k, v) in framework_ports {
        if k == "PORT" && has_primary_port {
            continue;
        }
        ports.entry(k).or_insert(v);
    }

    if !options.yes {
        write_init_preview(
            writer,
            &main_branch,
            &ports,
            &env_files,
            &environment,
            &cache_dirs,
            &docker,
        )?;
        if !prompt_yes_no(reader, writer, "Write .git-claw.toml? [Y/n]: ", true)? {
            return Err(WorkflowError::ExecutionFailed(
                "Initialization aborted by user".to_string(),
            ));
        }
    }

    let content = generate_init_toml(
        &main_branch,
        &ports,
        &env_files,
        &docker,
        &environment,
        &cache_dirs,
    );
    fs::write(&target, content)?;

    Ok(InitSummary {
        config_path: target.to_string_lossy().to_string(),
        main_branch,
        ports,
        copy_files: env_files,
        environment_type: environment.r#type,
        compose_file: docker.compose_file,
    })
}

/// Runs repository initialization and returns structured configuration metadata.
///
/// Rejects `json == true` unless `options.yes == true`, ensuring automation never hangs on prompts.
///
/// # Examples
///
/// ```no_run
/// use git_claw::workflow::init::{run_init_workflow_summary, InitOptions};
/// use tempfile::tempdir;
///
/// # fn run() -> Result<(), git_claw::workflow::WorkflowError> {
/// let dir = tempdir().unwrap();
/// let summary = run_init_workflow_summary(
///     InitOptions { yes: true, repo_root: Some(dir.path()) },
///     true,
/// )?;
/// assert_eq!(summary.main_branch, "main");
/// # Ok(())
/// # }
/// ```
pub fn run_init_workflow_summary(
    options: InitOptions<'_>,
    json: bool,
) -> Result<InitSummary, WorkflowError> {
    if json && !options.yes {
        return Err(WorkflowError::ExecutionFailed(
            "Cannot use --json with interactive init; pass --yes (-y) for non-interactive execution".to_string(),
        ));
    }

    if json {
        let mut empty = std::io::empty();
        let mut sink = std::io::sink();
        return run_init_workflow_with_io(options, &mut empty, &mut sink);
    }

    let stdin = std::io::stdin();
    let mut locked = stdin.lock();
    let mut stdout = std::io::stdout();
    let summary = run_init_workflow_with_io(options, &mut locked, &mut stdout)?;
    print_success(format!(
        "Initialized .git-claw.toml configuration at {}",
        summary.config_path
    ));
    Ok(summary)
}

/// Runs the repository initialization workflow.
///
/// # Example
///
/// ```
/// use git_claw::workflow::init::{run_init_workflow, InitOptions};
/// use tempfile::tempdir;
///
/// let dir = tempdir().unwrap();
/// let opts = InitOptions { yes: true, repo_root: Some(dir.path()) };
/// let _ = run_init_workflow(opts);
/// ```
pub fn run_init_workflow(options: InitOptions) -> Result<PathBuf, WorkflowError> {
    run_init_workflow_summary(options, false).map(|s| PathBuf::from(s.config_path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use tempfile::tempdir;

    fn init_git_repo(branch: &str) -> tempfile::TempDir {
        let dir = tempdir().expect("tempdir");
        let output = std::process::Command::new("git")
            .args(["init", "-b", branch])
            .current_dir(dir.path())
            .output()
            .expect("git init");
        assert!(output.status.success());
        dir
    }

    #[test]
    fn test_init_with_io_overwrite_guard_and_custom_branch() {
        let dir = init_git_repo("main");
        let cfg = dir.path().join(".git-claw.toml");
        fs::write(&cfg, "# existing\n").expect("write existing");

        let mut decline = Cursor::new(b"n\n".as_slice());
        let mut out = Vec::new();
        let err = run_init_workflow_with_io(
            InitOptions {
                yes: false,
                repo_root: Some(dir.path()),
            },
            &mut decline,
            &mut out,
        );
        assert!(err.is_err());
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "# existing\n");

        let mut accept = Cursor::new(b"y\ndevelop\ny\n".as_slice());
        let mut out2 = Vec::new();
        let summary = run_init_workflow_with_io(
            InitOptions {
                yes: false,
                repo_root: Some(dir.path()),
            },
            &mut accept,
            &mut out2,
        )
        .expect("interactive init succeeds");
        assert_eq!(summary.main_branch, "develop");
        assert!(fs::read_to_string(&cfg)
            .unwrap()
            .contains("main_branch = \"develop\""));
    }

    #[test]
    fn test_init_with_io_yes_skips_stdin_reads() {
        let dir = init_git_repo("main");
        let cfg = dir.path().join(".git-claw.toml");
        fs::write(&cfg, "# old\n").expect("write old");

        let mut unread = Cursor::new(b"n\n".as_slice());
        let mut out = Vec::new();
        let summary = run_init_workflow_with_io(
            InitOptions {
                yes: true,
                repo_root: Some(dir.path()),
            },
            &mut unread,
            &mut out,
        )
        .expect("yes overwrites without reading stdin");
        assert_eq!(unread.position(), 0);
        assert!(out.is_empty());
        assert_eq!(summary.main_branch, "main");
    }

    #[test]
    fn test_init_with_io_final_confirmation_decline() {
        let dir = init_git_repo("main");
        let mut decline = Cursor::new(b"\nn\n".as_slice());
        let mut out = Vec::new();
        let res = run_init_workflow_with_io(
            InitOptions {
                yes: false,
                repo_root: Some(dir.path()),
            },
            &mut decline,
            &mut out,
        );
        assert!(res.is_err());
        assert!(!dir.path().join(".git-claw.toml").exists());
    }

    #[test]
    fn test_scan_environment_pyenv_and_venv() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(".python-version"), "tune\n").unwrap();
        fs::create_dir_all(dir.path().join(".venv")).unwrap();

        let (env, cache_dir) = scan_environment(dir.path());
        assert_eq!(env.r#type.as_deref(), Some("pyenv"));
        assert_eq!(env.name.as_deref(), Some("tune"));
        assert!(env.copy_files.contains(&".python-version".to_string()));
        assert_eq!(cache_dir, None);
    }

    #[test]
    fn test_scan_environment_uv() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("uv.lock"), "# lockfile").unwrap();

        let (env, cache_dir) = scan_environment(dir.path());
        assert_eq!(env.r#type.as_deref(), Some("uv"));
        assert_eq!(env.name, None);
        assert_eq!(cache_dir, None);

        fs::create_dir_all(dir.path().join(".venv")).unwrap();
        let (_, cache_dir_with_venv) = scan_environment(dir.path());
        assert_eq!(cache_dir_with_venv.as_deref(), Some(".venv"));
    }

    #[test]
    fn test_scan_environment_node_files() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(".nvmrc"), "v20.0.0\n").unwrap();
        fs::write(dir.path().join(".node-version"), "20\n").unwrap();
        fs::write(dir.path().join(".envrc"), "use flake\n").unwrap();

        let (env, cache_dir) = scan_environment(dir.path());
        assert_eq!(env.r#type, None);
        assert!(env.copy_files.contains(&".nvmrc".to_string()));
        assert!(env.copy_files.contains(&".node-version".to_string()));
        assert!(env.copy_files.contains(&".envrc".to_string()));
        assert_eq!(cache_dir, None);
    }
}
