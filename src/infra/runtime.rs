//! Non-invasive runtime shims managed by `git-claw`.
//!
//! Provides a lightweight Python `sitecustomize.py` shim that adapts framework default
//! development server ports (such as Django's `runserver`) to the active worktree slot
//! without modifying project source files.

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

/// Python `sitecustomize.py` shim that adapts Django `runserver` default ports to the active slot.
const PYTHON_SITECUSTOMIZE_SHIM: &str = r#""""Non-invasive git-claw Python runtime port shim.

Overrides Django's ``runserver`` default port (``Command.default_port``) when
running inside an active git-claw worktree slot, while preserving any explicit
port passed on the command line.

Example::

    CLAW_SLOT_ID=1 CLAW_DEFAULT_PORT=8001 PYTHONPATH=~/.git-claw/runtime/python \
        python manage.py runserver
"""

import importlib.abc
import importlib.machinery
import importlib.util
import os
import sys

_TARGET_MODULES = frozenset(
    (
        "django.core.management.commands.runserver",
        "django.contrib.staticfiles.management.commands.runserver",
    )
)


def _chain_existing_sitecustomize(shim_dir):
    """Load any pre-existing ``sitecustomize`` module later on ``sys.path``.

    :param shim_dir: Real path of the git-claw shim directory to exclude.
    :return: None.
    """
    try:
        cwd_real = os.path.realpath(os.getcwd())
        filtered_path = []
        for entry in sys.path:
            resolved = cwd_real if entry == "" else os.path.realpath(entry)
            if resolved != shim_dir:
                filtered_path.append(entry)
        spec = importlib.machinery.PathFinder.find_spec("sitecustomize", filtered_path)
        if spec is not None and spec.loader is not None:
            module = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(module)
    except Exception:
        return


class _ClawPortLoader(importlib.abc.Loader):
    """Loader wrapper that sets ``Command.default_port`` after module execution."""

    def __init__(self, loader, port):
        """Initialize the wrapper with an underlying loader and target port.

        :param loader: Underlying import loader for the Django command module.
        :param port: Target port string for the active worktree slot.
        :return: None.
        """
        self._loader = loader
        self._port = port

    def create_module(self, spec):
        """Delegate module creation to the wrapped loader when supported.

        :param spec: ModuleSpec being loaded.
        :return: Created module object or None for default creation.
        """
        create = getattr(self._loader, "create_module", None)
        if create is not None:
            return create(spec)
        return None

    def exec_module(self, module):
        """Execute the wrapped module and patch ``Command.default_port``.

        :param module: Module instance to execute.
        :return: None.
        """
        self._loader.exec_module(module)
        command_cls = getattr(module, "Command", None)
        if command_cls is not None:
            command_cls.default_port = self._port

    def __getattr__(self, name):
        """Forward attribute lookups to the underlying loader.

        :param name: Attribute name requested on the loader.
        :return: Attribute value from the wrapped loader.
        """
        return getattr(self._loader, name)


class _ClawDjangoPortFinder(importlib.abc.MetaPathFinder):
    """MetaPathFinder that wraps Django ``runserver`` command loaders."""

    def __init__(self, port):
        """Initialize the finder with the slot's default port.

        :param port: Target port string for the active worktree slot.
        :return: None.
        """
        self._port = port
        self._active = False

    def find_spec(self, fullname, path, target=None):
        """Intercept Django ``runserver`` module specs and wrap their loader.

        :param fullname: Fully qualified module name being imported.
        :param path: Parent package search path or None.
        :param target: Optional target module for reloads.
        :return: Wrapped ModuleSpec or None.
        """
        if self._active or fullname not in _TARGET_MODULES:
            return None
        self._active = True
        try:
            for finder in sys.meta_path:
                if finder is self:
                    continue
                find_spec = getattr(finder, "find_spec", None)
                if find_spec is None:
                    continue
                spec = find_spec(fullname, path, target)
                if spec is not None and spec.loader is not None and hasattr(
                    spec.loader, "exec_module"
                ):
                    spec.loader = _ClawPortLoader(spec.loader, self._port)
                    return spec
            return None
        finally:
            self._active = False


def _install_port_hook():
    """Install the Django ``runserver`` port hook when a git-claw slot is active.

    :return: None.
    """
    slot_id = os.environ.get("CLAW_SLOT_ID", "").strip()
    port = (os.environ.get("CLAW_DEFAULT_PORT") or os.environ.get("PORT") or "").strip()
    if not slot_id or not port or not port.isdigit():
        return
    if "runserver" not in sys.argv:
        return
    sys.meta_path.insert(0, _ClawDjangoPortFinder(port))


_chain_existing_sitecustomize(os.path.realpath(os.path.dirname(__file__)))
try:
    _install_port_hook()
except Exception:
    pass
"#;

/// Resolves the directory path storing the managed Python runtime shim.
///
/// Uses `GIT_CLAW_HOME` when set and non-empty, otherwise falls back to `$HOME/.git-claw`
/// (or `%USERPROFILE%\.git-claw` on Windows, or the system temp directory).
///
/// # Examples
///
/// ```
/// use git_claw::infra::runtime::resolve_runtime_python_dir;
///
/// let dir = resolve_runtime_python_dir().unwrap();
/// assert!(dir.ends_with("runtime/python"));
/// ```
pub fn resolve_runtime_python_dir() -> Result<PathBuf, io::Error> {
    let base = if let Ok(custom) = env::var("GIT_CLAW_HOME") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            PathBuf::from(trimmed)
        } else {
            default_git_claw_home()
        }
    } else {
        default_git_claw_home()
    };

    Ok(base.join("runtime").join("python"))
}

fn default_git_claw_home() -> PathBuf {
    if let Ok(home) = env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".git-claw");
        }
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        if !profile.trim().is_empty() {
            return PathBuf::from(profile).join(".git-claw");
        }
    }
    env::temp_dir().join("git-claw")
}

/// Ensures the managed Python `sitecustomize.py` runtime shim exists and is up to date.
///
/// Creates `<GIT_CLAW_HOME or ~/.git-claw>/runtime/python/sitecustomize.py` idempotently,
/// only rewriting the file when its content differs from the embedded shim.
///
/// # Examples
///
/// ```
/// use git_claw::infra::runtime::ensure_python_runtime_shim;
///
/// let shim_dir = ensure_python_runtime_shim().unwrap();
/// assert!(shim_dir.join("sitecustomize.py").is_file());
/// ```
pub fn ensure_python_runtime_shim() -> Result<PathBuf, io::Error> {
    let dir = resolve_runtime_python_dir()?;
    fs::create_dir_all(&dir)?;

    let shim_path = dir.join("sitecustomize.py");
    let needs_write = match fs::read_to_string(&shim_path) {
        Ok(existing) => existing != PYTHON_SITECUSTOMIZE_SHIM,
        Err(_) => true,
    };

    if needs_write {
        fs::write(&shim_path, PYTHON_SITECUSTOMIZE_SHIM)?;
    }

    Ok(dir)
}
