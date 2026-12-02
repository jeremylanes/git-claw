use git_claw::infra::runtime::{ensure_python_runtime_shim, resolve_runtime_python_dir};
use std::fs;
use std::process::Command;
use std::sync::Mutex;
use tempfile::tempdir;

static ENV_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn test_ensure_python_runtime_shim_creates_sitecustomize() {
    let _guard = ENV_LOCK.lock().expect("lock env");
    let home_dir = tempdir().expect("tempdir");
    std::env::set_var("GIT_CLAW_HOME", home_dir.path());

    let resolved = resolve_runtime_python_dir().expect("resolve runtime dir");
    assert_eq!(resolved, home_dir.path().join("runtime/python"));

    let shim_dir = ensure_python_runtime_shim().expect("ensure shim");
    assert_eq!(shim_dir, resolved);

    let sitecustomize = shim_dir.join("sitecustomize.py");
    assert!(sitecustomize.is_file(), "sitecustomize.py must exist");

    let content = fs::read_to_string(&sitecustomize).expect("read sitecustomize.py");
    assert!(content.contains("CLAW_SLOT_ID"));
    assert!(content.contains("CLAW_DEFAULT_PORT"));
    assert!(content.contains("django.core.management.commands.runserver"));
    assert!(content.contains("django.contrib.staticfiles.management.commands.runserver"));

    // Idempotent second call succeeds and preserves file
    let shim_dir_2 = ensure_python_runtime_shim().expect("ensure shim idempotent");
    assert_eq!(shim_dir_2, shim_dir);

    std::env::remove_var("GIT_CLAW_HOME");
}

#[test]
fn test_python_sitecustomize_patches_mock_django_runserver_port() {
    if Command::new("python3").arg("--version").output().is_err() {
        return;
    }

    let _guard = ENV_LOCK.lock().expect("lock env");
    let home_dir = tempdir().expect("tempdir");
    let mock_site = tempdir().expect("mock site");

    // Create a mock django.core.management.commands.runserver package
    let cmd_dir = mock_site.path().join("django/core/management/commands");
    fs::create_dir_all(&cmd_dir).expect("create mock django tree");
    fs::write(mock_site.path().join("django/__init__.py"), "").unwrap();
    fs::write(mock_site.path().join("django/core/__init__.py"), "").unwrap();
    fs::write(
        mock_site.path().join("django/core/management/__init__.py"),
        "",
    )
    .unwrap();
    fs::write(cmd_dir.join("__init__.py"), "").unwrap();
    fs::write(
        cmd_dir.join("runserver.py"),
        "class Command:\n    default_port = \"8000\"\n",
    )
    .unwrap();

    // Create staticfiles runserver mock as well
    let sf_dir = mock_site
        .path()
        .join("django/contrib/staticfiles/management/commands");
    fs::create_dir_all(&sf_dir).expect("create mock staticfiles tree");
    fs::write(mock_site.path().join("django/contrib/__init__.py"), "").unwrap();
    fs::write(
        mock_site
            .path()
            .join("django/contrib/staticfiles/__init__.py"),
        "",
    )
    .unwrap();
    fs::write(
        mock_site
            .path()
            .join("django/contrib/staticfiles/management/__init__.py"),
        "",
    )
    .unwrap();
    fs::write(sf_dir.join("__init__.py"), "").unwrap();
    fs::write(
        sf_dir.join("runserver.py"),
        "from django.core.management.commands.runserver import Command as CoreCommand\nclass Command(CoreCommand):\n    pass\n",
    )
    .unwrap();

    std::env::set_var("GIT_CLAW_HOME", home_dir.path());
    let shim_dir = ensure_python_runtime_shim().expect("ensure shim");
    std::env::remove_var("GIT_CLAW_HOME");

    let pythonpath = format!("{}:{}", shim_dir.display(), mock_site.path().display());

    // 1. With CLAW_SLOT_ID=1, CLAW_DEFAULT_PORT=8001, and "runserver" in sys.argv -> patched to "8001"
    let out_active = Command::new("python3")
        .args([
            "-c",
            "from django.core.management.commands.runserver import Command as C1; \
             from django.contrib.staticfiles.management.commands.runserver import Command as C2; \
             print(f'{C1.default_port},{C2.default_port}')",
            "runserver",
        ])
        .env("PYTHONPATH", &pythonpath)
        .env("CLAW_SLOT_ID", "1")
        .env("CLAW_DEFAULT_PORT", "8001")
        .output()
        .expect("run python3 active");

    assert!(
        out_active.status.success(),
        "python3 failed: {}",
        String::from_utf8_lossy(&out_active.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out_active.stdout).trim(),
        "8001,8001"
    );

    // 2. Without CLAW_SLOT_ID -> default_port remains "8000"
    let out_inactive = Command::new("python3")
        .args([
            "-c",
            "from django.core.management.commands.runserver import Command; print(Command.default_port)",
            "runserver",
        ])
        .env("PYTHONPATH", &pythonpath)
        .env_remove("CLAW_SLOT_ID")
        .env("CLAW_DEFAULT_PORT", "8001")
        .output()
        .expect("run python3 inactive");

    assert!(
        out_inactive.status.success(),
        "python3 inactive failed: {}",
        String::from_utf8_lossy(&out_inactive.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out_inactive.stdout).trim(), "8000");

    // 3. Without "runserver" in sys.argv -> default_port remains "8000"
    let out_other_cmd = Command::new("python3")
        .args([
            "-c",
            "from django.core.management.commands.runserver import Command; print(Command.default_port)",
            "migrate",
        ])
        .env("PYTHONPATH", &pythonpath)
        .env("CLAW_SLOT_ID", "1")
        .env("CLAW_DEFAULT_PORT", "8001")
        .output()
        .expect("run python3 other cmd");

    assert!(out_other_cmd.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out_other_cmd.stdout).trim(),
        "8000"
    );
}
