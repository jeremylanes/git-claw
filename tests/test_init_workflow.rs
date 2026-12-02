use assert_cmd::Command;
use git_claw::core::config::Config;
use git_claw::workflow::{run_init_workflow, InitOptions};
use std::fs;
use tempfile::tempdir;

fn setup_repo() -> tempfile::TempDir {
    let repo_dir = tempdir().expect("repo dir");
    let repo_path = repo_dir.path();

    let init = std::process::Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(repo_path)
        .output()
        .expect("git init");
    assert!(init.status.success());

    let _ = std::process::Command::new("git")
        .args(["config", "user.name", "Tester"])
        .current_dir(repo_path)
        .output();
    let _ = std::process::Command::new("git")
        .args(["config", "user.email", "tester@test.local"])
        .current_dir(repo_path)
        .output();

    fs::write(repo_path.join("README.md"), "# Test Init").expect("write readme");

    let add = std::process::Command::new("git")
        .args(["add", "."])
        .current_dir(repo_path)
        .output()
        .expect("git add");
    assert!(add.status.success());

    let commit = std::process::Command::new("git")
        .args(["commit", "-m", "Initial commit"])
        .current_dir(repo_path)
        .output()
        .expect("git commit");
    assert!(commit.status.success());

    repo_dir
}

#[test]
fn test_init_workflow_scans_env_and_compose() {
    let repo = setup_repo();
    let repo_path = repo.path();

    // 1. Create untracked .env file with port variables
    let env_content = r#"
# App Configuration
DATABASE_URL=postgres://localhost:5432/mydb
APP_PORT=8000
DEBUG_PORT=9000
SECRET_KEY=supersecret
"#;
    fs::write(repo_path.join(".env"), env_content).expect("write .env");

    // 2. Create docker-compose.yml with shared service
    let compose_content = r#"
version: '3.8'

services:
  web:
    build: .
    container_name: my_app_web
    ports:
      - "8000:8000"
  postgres:
    image: postgres:15
    container_name: my_app_postgres

networks:
  default:
    name: tune_network
"#;
    fs::write(repo_path.join("docker-compose.yml"), compose_content).expect("write compose");

    // 3. Run init workflow
    let result = run_init_workflow(InitOptions {
        yes: true,
        repo_root: Some(repo_path),
    });
    assert!(result.is_ok(), "init workflow should succeed");

    let config_path = repo_path.join(".git-claw.toml");
    assert!(config_path.exists(), ".git-claw.toml should be created");

    // 4. Verify generated config can be parsed and has correct values
    let config = Config::load_or_default(&config_path, "test-repo").expect("parse config");

    assert_eq!(config.main_branch(), "main");
    assert_eq!(config.ports.get("APP_PORT"), Some(&8000));
    assert_eq!(config.ports.get("DEBUG_PORT"), Some(&9000));
    assert!(config.files.copy.contains(&".env".to_string()));
    assert_eq!(
        config.docker.compose_file.as_deref(),
        Some("docker-compose.yml")
    );
    assert_eq!(config.docker.network.as_deref(), Some("tune_network"));
    assert!(config
        .docker
        .shared_services
        .contains(&"postgres".to_string()));
}

#[test]
fn test_init_empty_repo() {
    let repo = setup_repo();
    let repo_path = repo.path();

    let result = run_init_workflow(InitOptions {
        yes: true,
        repo_root: Some(repo_path),
    });
    assert!(result.is_ok());

    let config_path = repo_path.join(".git-claw.toml");
    assert!(config_path.exists());

    let config = Config::load_or_default(&config_path, "empty-repo").expect("parse config");
    assert_eq!(config.main_branch(), "main");
    assert!(config.ports.is_empty());
    assert!(config.files.copy.is_empty());
    assert!(!config.docker.is_enabled());
}

#[test]
fn test_init_cli_command_yes() {
    let repo = setup_repo();
    let repo_path = repo.path();

    fs::write(repo_path.join(".env"), "PORT=5000\n").expect("write .env");

    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.args(["init", "--yes"])
        .current_dir(repo_path)
        .assert()
        .success()
        .stdout(predicates::str::contains("Initialized .git-claw.toml"));

    let config_path = repo_path.join(".git-claw.toml");
    assert!(config_path.exists());

    let config = Config::load_or_default(&config_path, "cli-repo").expect("parse config");
    assert_eq!(config.ports.get("PORT"), Some(&5000));
    assert!(config.files.copy.contains(&".env".to_string()));
}

#[test]
fn test_init_workflow_scans_environment_pyenv_and_venv() {
    let repo = setup_repo();
    let repo_path = repo.path();

    fs::write(repo_path.join(".python-version"), "tune\n").expect("write .python-version");
    fs::create_dir_all(repo_path.join(".venv")).expect("create .venv dir");

    let result = run_init_workflow(InitOptions {
        yes: true,
        repo_root: Some(repo_path),
    });
    assert!(result.is_ok());

    let config_path = repo_path.join(".git-claw.toml");
    let raw = fs::read_to_string(&config_path).expect("read .git-claw.toml");
    assert!(raw.contains("[environment]"));
    assert!(raw.contains("type = \"pyenv\""));
    assert!(raw.contains("name = \"tune\""));
    assert!(raw.contains("copy_files = [\".python-version\"]"));
    assert!(!raw.contains("\".venv\""));

    let config = Config::load_or_default(&config_path, "env-repo").expect("parse config");
    assert_eq!(config.environment.r#type.as_deref(), Some("pyenv"));
    assert_eq!(config.environment.name.as_deref(), Some("tune"));
    assert!(config
        .environment
        .copy_files
        .contains(&".python-version".to_string()));
    assert!(
        config.cache.directories.is_empty(),
        "pyenv project must not add .venv to [cache] directories"
    );
}

#[test]
fn test_init_workflow_scans_uv() {
    let repo = setup_repo();
    let repo_path = repo.path();

    fs::write(repo_path.join("uv.lock"), "# uv lockfile").expect("write uv.lock");

    let result = run_init_workflow(InitOptions {
        yes: true,
        repo_root: Some(repo_path),
    });
    assert!(result.is_ok());

    let config_path = repo_path.join(".git-claw.toml");
    let config = Config::load_or_default(&config_path, "uv-repo").expect("parse config");
    assert_eq!(config.environment.r#type.as_deref(), Some("uv"));
    assert_eq!(config.environment.name, None);
    assert!(
        config.cache.directories.is_empty(),
        "must not invent .venv cache entry when .venv directory does not exist"
    );
}

#[test]
fn test_init_pyenv_with_uv_lock_does_not_add_phantom_venv() {
    let repo = setup_repo();
    let repo_path = repo.path();

    fs::create_dir_all(repo_path.join("backend")).expect("create backend dir");
    fs::write(repo_path.join("backend/.python-version"), "de-tech\n").expect("write pyenv");
    fs::write(repo_path.join("backend/uv.lock"), "# uv lockfile").expect("write uv.lock");

    let result = run_init_workflow(InitOptions {
        yes: true,
        repo_root: Some(repo_path),
    });
    assert!(result.is_ok());

    let config_path = repo_path.join(".git-claw.toml");
    let config = Config::load_or_default(&config_path, "det-tech").expect("parse config");
    assert_eq!(config.environment.r#type.as_deref(), Some("pyenv"));
    assert_eq!(config.environment.name.as_deref(), Some("de-tech"));
    assert!(
        config.cache.directories.is_empty(),
        "pyenv project without .venv must not declare backend/.venv cache"
    );
}

#[test]
fn test_init_interactive_overwrite_declined_preserves_existing() {
    let repo = setup_repo();
    let repo_path = repo.path();
    let config_path = repo_path.join(".git-claw.toml");
    let sentinel = "# preserved\n[project]\nmain_branch = \"custom\"\n";
    fs::write(&config_path, sentinel).expect("write sentinel config");

    // Answering 'n' to overwrite prompt must abort without changing the file
    let mut cmd_no = Command::cargo_bin("git-claw").expect("binary exists");
    cmd_no
        .arg("init")
        .current_dir(repo_path)
        .write_stdin("n\n")
        .assert()
        .failure();
    assert_eq!(fs::read_to_string(&config_path).unwrap(), sentinel);

    // Answering empty Enter (default [y/N]) must also abort without changing the file
    let mut cmd_enter = Command::cargo_bin("git-claw").expect("binary exists");
    cmd_enter
        .arg("init")
        .current_dir(repo_path)
        .write_stdin("\n")
        .assert()
        .failure();
    assert_eq!(fs::read_to_string(&config_path).unwrap(), sentinel);
}

#[test]
fn test_init_interactive_overwrite_confirmed_and_custom_branch() {
    let repo = setup_repo();
    let repo_path = repo.path();
    let config_path = repo_path.join(".git-claw.toml");
    fs::write(&config_path, "# old config\n").expect("write old config");

    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.arg("init")
        .current_dir(repo_path)
        .write_stdin("y\ndevelop\n\n")
        .assert()
        .success()
        .stdout(predicates::str::contains("Overwrite? [y/N]:"))
        .stdout(predicates::str::contains("Main branch [main]:"))
        .stdout(predicates::str::contains("Write .git-claw.toml? [Y/n]:"))
        .stdout(predicates::str::contains("Initialized .git-claw.toml"));

    let config = Config::load_or_default(&config_path, "custom-repo").expect("parse config");
    assert_eq!(config.main_branch(), "develop");
}

#[test]
fn test_init_interactive_final_confirmation_declined_aborts() {
    let repo = setup_repo();
    let repo_path = repo.path();
    let config_path = repo_path.join(".git-claw.toml");

    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.arg("init")
        .current_dir(repo_path)
        .write_stdin("\nn\n")
        .assert()
        .failure();

    assert!(!config_path.exists());
}

#[test]
fn test_init_interactive_detects_master_branch_default() {
    let repo_dir = tempdir().expect("repo dir");
    let repo_path = repo_dir.path();
    let init = std::process::Command::new("git")
        .args(["init", "-b", "master"])
        .current_dir(repo_path)
        .output()
        .expect("git init master");
    assert!(init.status.success());

    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.arg("init")
        .current_dir(repo_path)
        .write_stdin("\n\n")
        .assert()
        .success()
        .stdout(predicates::str::contains("Main branch [master]:"));

    let config = Config::load_or_default(&repo_path.join(".git-claw.toml"), "master-repo")
        .expect("parse config");
    assert_eq!(config.main_branch(), "master");
}

#[test]
fn test_scan_framework_ports_django_monorepo_and_bin_scripts() {
    use git_claw::workflow::init::scan_framework_ports;

    // 1. Django monorepo with backend/src/manage.py -> PORT=8000
    let django_dir = tempdir().expect("django tempdir");
    fs::create_dir_all(django_dir.path().join("backend/src")).expect("create backend/src");
    fs::write(
        django_dir.path().join("backend/src/manage.py"),
        "#!/usr/bin/env python\n",
    )
    .expect("write manage.py");

    let ports = scan_framework_ports(django_dir.path());
    assert_eq!(ports.get("PORT"), Some(&8000));

    // 2. Script in backend/bin/up with ${PORT:-8080} and ${APP_PORT:-9090}
    let script_dir = tempdir().expect("script tempdir");
    fs::create_dir_all(script_dir.path().join("backend/bin")).expect("create backend/bin");
    fs::write(
        script_dir.path().join("backend/bin/up"),
        "#!/bin/sh\npython manage.py runserver 0.0.0.0:${PORT:-8080}\n# ${APP_PORT:-9090}\n",
    )
    .expect("write bin/up");
    fs::write(script_dir.path().join("backend/manage.py"), "").expect("write manage.py");

    let script_ports = scan_framework_ports(script_dir.path());
    assert_eq!(script_ports.get("PORT"), Some(&8080));
    assert_eq!(script_ports.get("APP_PORT"), Some(&9090));

    // 3. Vite + package.json -> VITE_PORT=5173 and PORT=3000
    let vite_dir = tempdir().expect("vite tempdir");
    fs::write(vite_dir.path().join("vite.config.ts"), "export default {}").expect("vite config");
    fs::write(vite_dir.path().join("package.json"), "{}").expect("package.json");

    let vite_ports = scan_framework_ports(vite_dir.path());
    assert_eq!(vite_ports.get("VITE_PORT"), Some(&5173));
    assert_eq!(vite_ports.get("PORT"), Some(&3000));

    // 4. Bare directory -> empty
    let bare_dir = tempdir().expect("bare tempdir");
    assert!(scan_framework_ports(bare_dir.path()).is_empty());
}

#[test]
fn test_init_workflow_django_monorepo_detects_ports_and_pyenv() {
    let repo = setup_repo();
    let repo_path = repo.path();

    fs::create_dir_all(repo_path.join("backend/src")).expect("create backend/src");
    fs::write(
        repo_path.join("backend/src/manage.py"),
        "#!/usr/bin/env python\n",
    )
    .expect("write manage.py");
    fs::write(repo_path.join("backend/.python-version"), "3.14.0\n")
        .expect("write backend/.python-version");
    fs::create_dir_all(repo_path.join("backend/.venv")).expect("create backend/.venv");

    run_init_workflow(InitOptions {
        yes: true,
        repo_root: Some(repo_path),
    })
    .expect("init succeeds");

    let config =
        Config::load_or_default(&repo_path.join(".git-claw.toml"), "monorepo").expect("parse");
    assert_eq!(config.ports.get("PORT"), Some(&8000));
    assert_eq!(config.environment.r#type.as_deref(), Some("pyenv"));
    assert_eq!(config.environment.name.as_deref(), Some("3.14.0"));
    assert!(config
        .environment
        .copy_files
        .contains(&"backend/.python-version".to_string()));
    assert!(
        config.cache.directories.is_empty(),
        "pyenv monorepo must not add backend/.venv to [cache] directories"
    );
}

#[test]
fn test_init_workflow_does_not_overwrite_explicit_env_port_with_framework_default() {
    let repo = setup_repo();
    let repo_path = repo.path();

    fs::write(repo_path.join(".env"), "PORT=8123\n").expect("write .env");
    fs::write(repo_path.join("manage.py"), "#!/usr/bin/env python\n").expect("write manage.py");

    run_init_workflow(InitOptions {
        yes: true,
        repo_root: Some(repo_path),
    })
    .expect("init succeeds");

    let config =
        Config::load_or_default(&repo_path.join(".git-claw.toml"), "explicit-repo").expect("parse");
    assert_eq!(config.ports.get("PORT"), Some(&8123));
}
