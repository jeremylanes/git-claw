//! Shell integration workflow (`git claw shell-hook`).
//!
//! Emits shell wrapper functions for Bash, Zsh, and Fish enabling automatic directory
//! navigation (`cd`) upon worktree creation, switching, and finishing.

use crate::workflow::error::WorkflowError;

/// Options for shell hook generation.
///
/// :param shell: Target shell name (e.g., "bash", "zsh", "fish").
///
/// # Example
///
/// ```
/// use git_claw::workflow::ShellHookOptions;
///
/// let options = ShellHookOptions { shell: "fish" };
/// assert_eq!(options.shell, "fish");
/// ```
pub struct ShellHookOptions<'a> {
    pub shell: &'a str,
}

/// Generates POSIX-compatible shell integration functions for Bash and Zsh.
///
/// :return: Shell script containing `claw` and `git` wrapper functions.
///
/// # Example
///
/// ```
/// use git_claw::workflow::shell::generate_posix_hook;
///
/// let script = generate_posix_hook();
/// assert!(script.contains("claw()"));
/// assert!(script.contains("main_dest"));
/// assert!(script.contains("should_cd"));
/// ```
pub fn generate_posix_hook() -> String {
    r#"# git-claw shell integration for bash and zsh
# Usage: eval "$(git claw shell-hook)" or eval "$(git-claw shell-hook)"

claw() {
    if [ "$1" = "cd" ]; then
        local dest
        if [ -n "$2" ]; then
            dest="$(command git-claw cd "$2")" || return $?
        else
            dest="$(command git-claw cd)" || return $?
        fi
        if [ -n "$dest" ]; then
            cd "$dest" || return $?
        fi
    elif [ "$2" = "start" ] && { [ "$1" = "feature" ] || [ "$1" = "bugfix" ] || [ "$1" = "hotfix" ] || [ "$1" = "spike" ]; }; then
        local target_name=""
        local should_cd=0
        for arg in "$@"; do
            case "$arg" in
                --cd) should_cd=1 ;;
                feature|bugfix|hotfix|spike|start|--*) ;;
                *) [ -z "$target_name" ] && target_name="$arg" ;;
            esac
        done
        command git-claw "$@" || return $?
        if [ $should_cd -eq 1 ] && [ -n "$target_name" ]; then
            local dest
            dest="$(command git-claw cd "$target_name")" || return $?
            if [ -n "$dest" ]; then
                cd "$dest" || return $?
            fi
        fi
    elif [ "$2" = "start" ] && { [ "$1" = "issue" ] || [ "$1" = "issues" ]; }; then
        local target_name=""
        local custom_name=""
        local should_cd=0
        local skip_next=""
        local arg_idx=0
        for arg in "$@"; do
            arg_idx=$((arg_idx + 1))
            if [ $arg_idx -le 2 ]; then
                continue
            fi
            if [ "$skip_next" = "name" ]; then
                custom_name="$arg"
                skip_next=""
                continue
            elif [ -n "$skip_next" ]; then
                skip_next=""
                continue
            fi
            case "$arg" in
                --cd) should_cd=1 ;;
                --name) skip_next="name" ;;
                --name=*) custom_name="${arg#--name=}" ;;
                --type|-t|--remote) skip_next="val" ;;
                --type=*|-t=*|--remote=*) ;;
                -*) ;;
                *) [ -z "$target_name" ] && target_name="$arg" ;;
            esac
        done
        command git-claw "$@" || return $?
        local cd_target="$target_name"
        [ -n "$custom_name" ] && cd_target="$custom_name"
        if [ $should_cd -eq 1 ] && [ -n "$cd_target" ]; then
            local dest
            dest="$(command git-claw cd "$cd_target")" || return $?
            if [ -n "$dest" ]; then
                cd "$dest" || return $?
            fi
        fi
    elif [ "$2" = "checkout" ] && { [ "$1" = "pr" ] || [ "$1" = "pull-request" ] || [ "$1" = "mr" ]; }; then
        local target_name=""
        local custom_name=""
        local should_cd=0
        local skip_next=""
        local arg_idx=0
        for arg in "$@"; do
            arg_idx=$((arg_idx + 1))
            if [ $arg_idx -le 2 ]; then
                continue
            fi
            if [ "$skip_next" = "name" ]; then
                custom_name="$arg"
                skip_next=""
                continue
            elif [ -n "$skip_next" ]; then
                skip_next=""
                continue
            fi
            case "$arg" in
                --cd) should_cd=1 ;;
                --name) skip_next="name" ;;
                --name=*) custom_name="${arg#--name=}" ;;
                --remote) skip_next="val" ;;
                --remote=*) ;;
                -*) ;;
                *) [ -z "$target_name" ] && target_name="$arg" ;;
            esac
        done
        command git-claw "$@" || return $?
        local cd_target="$target_name"
        [ -n "$custom_name" ] && cd_target="$custom_name"
        if [ $should_cd -eq 1 ] && [ -n "$cd_target" ]; then
            local dest
            dest="$(command git-claw cd "$cd_target")" || return $?
            if [ -n "$dest" ]; then
                cd "$dest" || return $?
            fi
        fi
    elif [ "$1" = "finish" ] || [ "$2" = "finish" ] || { [ "$1" = "spike" ] && [ "$2" = "drop" ]; } || { { [ "$1" = "pr" ] || [ "$1" = "pull-request" ] || [ "$1" = "mr" ]; } && { [ "$2" = "sync" ] || [ "$2" = "merge" ]; }; }; then
        local main_dest
        main_dest="$(command git-claw cd main 2>/dev/null || command git-claw cd 2>/dev/null)"
        command git-claw "$@"
        local ret=$?
        if [ $ret -eq 0 ] && [ ! -d "$PWD" ]; then
            if [ -z "$main_dest" ] && [ -f /tmp/.git_claw_target_cd ]; then
                main_dest="$(cat /tmp/.git_claw_target_cd 2>/dev/null)"
            fi
            if [ -n "$main_dest" ]; then
                cd "$main_dest" || return $?
            fi
        fi
        rm -f /tmp/.git_claw_target_cd 2>/dev/null
        return $ret
    else
        command git-claw "$@"
    fi
}

git() {
    if [ "$1" = "claw" ]; then
        shift
        claw "$@"
    else
        command git "$@"
    fi
}

_claw_auto_env() {
    local _dir="$PWD"
    local _env_file=""
    while [ -n "$_dir" ]; do
        if [ -f "$_dir/.env.worktree" ]; then
            _env_file="$_dir/.env.worktree"
            break
        fi
        if [ "$_dir" = "/" ]; then
            break
        fi
        _dir="${_dir%/*}"
        [ -z "$_dir" ] && _dir="/"
    done

    if [ "$_env_file" = "${_CLAW_ACTIVE_ENV_FILE:-}" ]; then
        return 0
    fi

    if [ -n "${_CLAW_ACTIVE_VARS:-}" ]; then
        local _v
        local _rest="$_CLAW_ACTIVE_VARS"
        while [ -n "$_rest" ]; do
            _v="${_rest%% *}"
            unset "$_v"
            case "$_rest" in
                *" "*) _rest="${_rest#* }" ;;
                *) _rest="" ;;
            esac
        done
        _CLAW_ACTIVE_VARS=""
    fi

    if [ "${_CLAW_HAS_PREV_PYTHONPATH:-0}" = "1" ]; then
        if [ "${_CLAW_HAD_PYTHONPATH:-0}" = "1" ]; then
            export PYTHONPATH="$_CLAW_PREV_PYTHONPATH"
        else
            unset PYTHONPATH
        fi
        unset _CLAW_HAS_PREV_PYTHONPATH _CLAW_HAD_PYTHONPATH _CLAW_PREV_PYTHONPATH
    fi

    if [ "${_CLAW_HAS_PREV_PATH:-0}" = "1" ]; then
        export PATH="$_CLAW_PREV_PATH"
        unset _CLAW_HAS_PREV_PATH _CLAW_PREV_PATH
    fi

    _CLAW_ACTIVE_ENV_FILE="$_env_file"
    if [ -z "$_env_file" ]; then
        return 0
    fi

    local _cr
    _cr="$(printf '\r')"
    local _line _key _val _venv_bin
    while IFS= read -r _line || [ -n "$_line" ]; do
        _line="${_line%"$_cr"}"
        _line="${_line#"${_line%%[![:space:]]*}"}"
        case "$_line" in
            ""|\#*) continue ;;
            *=*) ;;
            *) continue ;;
        esac
        _key="${_line%%=*}"
        _val="${_line#*=}"
        _key="${_key%"${_key##*[![:space:]]}"}"
        case "$_key" in
            [A-Za-z_]*) ;;
            *) continue ;;
        esac
        case "$_key" in
            *[!A-Za-z0-9_]*) continue ;;
        esac
        case "$_val" in
            \"*\") _val="${_val#\"}"; _val="${_val%\"}" ;;
            \'*\') _val="${_val#\'}"; _val="${_val%\'}" ;;
        esac
        if [ "$_key" = "PATH" ]; then
            _venv_bin="${_val%:\$PATH}"
            _venv_bin="${_venv_bin%:\$\{PATH\}}"
            if [ -n "$_venv_bin" ]; then
                if [ "${_CLAW_HAS_PREV_PATH:-0}" != "1" ]; then
                    _CLAW_PREV_PATH="$PATH"
                    _CLAW_HAS_PREV_PATH=1
                fi
                export PATH="${_venv_bin}:${PATH}"
            fi
            continue
        fi
        if [ "$_key" = "PYTHONPATH" ]; then
            continue
        fi
        export "$_key=$_val"
        if [ -n "${_CLAW_ACTIVE_VARS:-}" ]; then
            _CLAW_ACTIVE_VARS="$_CLAW_ACTIVE_VARS $_key"
        else
            _CLAW_ACTIVE_VARS="$_key"
        fi
    done < "$_env_file"

    if [ -n "${CLAW_PYTHONPATH:-}" ]; then
        _CLAW_HAS_PREV_PYTHONPATH=1
        if [ "${PYTHONPATH+x}" = "x" ]; then
            _CLAW_HAD_PYTHONPATH=1
            _CLAW_PREV_PYTHONPATH="$PYTHONPATH"
            if [ -n "$PYTHONPATH" ]; then
                export PYTHONPATH="${CLAW_PYTHONPATH}:${PYTHONPATH}"
            else
                export PYTHONPATH="$CLAW_PYTHONPATH"
            fi
        else
            _CLAW_HAD_PYTHONPATH=0
            export PYTHONPATH="$CLAW_PYTHONPATH"
        fi
    fi
}

if [ -n "${ZSH_VERSION:-}" ]; then
    case " ${chpwd_functions[*]} " in
        *" _claw_auto_env "*) ;;
        *) chpwd_functions+=(_claw_auto_env) ;;
    esac
elif [ -n "${BASH_VERSION:-}" ]; then
    case ";${PROMPT_COMMAND:-};" in
        *";_claw_auto_env;"*|*";_claw_auto_env "*) ;;
        *)
            if [ -n "${PROMPT_COMMAND:-}" ]; then
                PROMPT_COMMAND="_claw_auto_env;${PROMPT_COMMAND}"
            else
                PROMPT_COMMAND="_claw_auto_env"
            fi
            ;;
    esac
fi
_claw_auto_env
"#
    .to_string()
}

/// Generates native shell integration functions for Fish shell.
///
/// :return: Fish script containing `claw` and `git` function definitions.
///
/// # Example
///
/// ```
/// use git_claw::workflow::shell::generate_fish_hook;
///
/// let script = generate_fish_hook();
/// assert!(script.contains("function claw"));
/// assert!(script.contains("function git"));
/// assert!(script.contains("main_dest"));
/// assert!(script.contains("should_cd"));
/// ```
pub fn generate_fish_hook() -> String {
    r#"# git-claw shell integration for fish
# Usage: git-claw shell-hook fish | source

function claw
    if test (count $argv) -eq 0
        command git-claw
        return $status
    end

    if test "$argv[1]" = "cd"
        set -l dest
        if test (count $argv) -gt 1
            set dest (command git-claw cd $argv[2])
        else
            set dest (command git-claw cd)
        end
        if test $status -eq 0; and test -n "$dest"
            builtin cd "$dest"
        end
    else if test (count $argv) -ge 2; and test "$argv[2]" = "start"; and contains -- "$argv[1]" feature bugfix hotfix spike
        set -l target_name
        set -l should_cd 0
        for arg in $argv
            switch $arg
                case "--cd"
                    set should_cd 1
                case feature bugfix hotfix spike start "--*"
                case "*"
                    if test -z "$target_name"
                        set target_name $arg
                    end
            end
        end
        command git-claw $argv
        set -l ret $status
        if test $ret -eq 0; and test $should_cd -eq 1; and test -n "$target_name"
            set -l dest (command git-claw cd $target_name)
            if test $status -eq 0; and test -n "$dest"
                builtin cd "$dest"
            end
        end
        return $ret
    else if test (count $argv) -ge 2; and test "$argv[2]" = "start"; and contains -- "$argv[1]" issue issues
        set -l target_name ""
        set -l custom_name ""
        set -l should_cd 0
        set -l skip_next ""
        if test (count $argv) -ge 3
            for arg in $argv[3..-1]
                if test "$skip_next" = "name"
                    set custom_name $arg
                    set skip_next ""
                    continue
                else if test -n "$skip_next"
                    set skip_next ""
                    continue
                end
                switch $arg
                    case "--cd"
                        set should_cd 1
                    case "--name"
                        set skip_next "name"
                    case "--name=*"
                        set custom_name (string replace -r '^--name=' '' -- "$arg")
                    case "--type" "-t" "--remote"
                        set skip_next "val"
                    case "--type=*" "-t=*" "--remote=*" "-*"
                    case "*"
                        if test -z "$target_name"
                            set target_name $arg
                        end
                end
            end
        end
        command git-claw $argv
        set -l ret $status
        set -l cd_target $target_name
        if test -n "$custom_name"
            set cd_target $custom_name
        end
        if test $ret -eq 0; and test $should_cd -eq 1; and test -n "$cd_target"
            set -l dest (command git-claw cd $cd_target)
            if test $status -eq 0; and test -n "$dest"
                builtin cd "$dest"
            end
        end
        return $ret
    else if test (count $argv) -ge 2; and test "$argv[2]" = "checkout"; and contains -- "$argv[1]" pr pull-request mr
        set -l target_name ""
        set -l custom_name ""
        set -l should_cd 0
        set -l skip_next ""
        if test (count $argv) -ge 3
            for arg in $argv[3..-1]
                if test "$skip_next" = "name"
                    set custom_name $arg
                    set skip_next ""
                    continue
                else if test -n "$skip_next"
                    set skip_next ""
                    continue
                end
                switch $arg
                    case "--cd"
                        set should_cd 1
                    case "--name"
                        set skip_next "name"
                    case "--name=*"
                        set custom_name (string replace -r '^--name=' '' -- "$arg")
                    case "--remote"
                        set skip_next "val"
                    case "--remote=*" "-*"
                    case "*"
                        if test -z "$target_name"
                            set target_name $arg
                        end
                end
            end
        end
        command git-claw $argv
        set -l ret $status
        set -l cd_target $target_name
        if test -n "$custom_name"
            set cd_target $custom_name
        end
        if test $ret -eq 0; and test $should_cd -eq 1; and test -n "$cd_target"
            set -l dest (command git-claw cd $cd_target)
            if test $status -eq 0; and test -n "$dest"
                builtin cd "$dest"
            end
        end
        return $ret
    else if test "$argv[1]" = "finish"; or begin test (count $argv) -ge 2; and test "$argv[2]" = "finish"; end; or begin test (count $argv) -ge 2; and test "$argv[1]" = "spike"; and test "$argv[2]" = "drop"; end; or begin test (count $argv) -ge 2; and contains -- "$argv[1]" pr pull-request mr; and contains -- "$argv[2]" sync merge; end
        set -l main_dest (command git-claw cd main 2>/dev/null; or command git-claw cd 2>/dev/null)
        command git-claw $argv
        set -l ret $status
        if test $ret -eq 0; and not test -d "$PWD"
            if test -z "$main_dest"; and test -f /tmp/.git_claw_target_cd
                set main_dest (cat /tmp/.git_claw_target_cd 2>/dev/null)
            end
            if test -n "$main_dest"
                builtin cd "$main_dest"
            end
        end
        command rm -f /tmp/.git_claw_target_cd 2>/dev/null
        return $ret
    else
        command git-claw $argv
    end
end

function git
    if test (count $argv) -gt 0; and test "$argv[1]" = "claw"

        claw $argv[2..-1]
    else
        command git $argv
    end
end

function _claw_auto_env --on-variable PWD
    set -l dir "$PWD"
    set -l env_file ""
    while test -n "$dir"
        if test -f "$dir/.env.worktree"
            set env_file "$dir/.env.worktree"
            break
        end
        if test "$dir" = "/"
            break
        end
        set dir (string replace -r '/[^/]*$' '' -- "$dir")
        if test -z "$dir"
            set dir "/"
        end
    end

    if test "$env_file" = "$_CLAW_ACTIVE_ENV_FILE"
        return 0
    end

    if set -q _CLAW_ACTIVE_VARS
        for _v in $_CLAW_ACTIVE_VARS
            set -e "$_v"
        end
        set -e _CLAW_ACTIVE_VARS
    end

    if test "$_CLAW_HAS_PREV_PYTHONPATH" = "1"
        if test "$_CLAW_HAD_PYTHONPATH" = "1"
            set -gx PYTHONPATH $_CLAW_PREV_PYTHONPATH
        else
            set -e PYTHONPATH
        end
        set -e _CLAW_HAS_PREV_PYTHONPATH
        set -e _CLAW_HAD_PYTHONPATH
        set -e _CLAW_PREV_PYTHONPATH
    end

    if test "$_CLAW_HAS_PREV_PATH" = "1"
        set -gx PATH $_CLAW_PREV_PATH
        set -e _CLAW_HAS_PREV_PATH
        set -e _CLAW_PREV_PATH
    end

    set -g _CLAW_ACTIVE_ENV_FILE "$env_file"
    if test -z "$env_file"
        return 0
    end

    while read -l _line
        set _line (string trim -- (string replace -r '\r$' '' -- "$_line"))
        if test -z "$_line"; or string match -qr '^#' -- "$_line"
            continue
        end
        if not string match -q '*=*' -- "$_line"
            continue
        end
        set -l _parts (string split -m 1 '=' -- "$_line")
        set -l _key (string trim -- "$_parts[1]")
        set -l _val "$_parts[2]"
        if not string match -qr '^[A-Za-z_][A-Za-z0-9_]*$' -- "$_key"
            continue
        end
        if string match -qr '^".*"$' -- "$_val"
            set _val (string sub -s 2 -e -1 -- "$_val")
        else if string match -qr "^'.*'\$" -- "$_val"
            set _val (string sub -s 2 -e -1 -- "$_val")
        end
        if test "$_key" = "PATH"
            set -l _venv_bin (string replace -r ':\$\{?PATH\}?$' '' -- "$_val")
            if test -n "$_venv_bin"
                if test "$_CLAW_HAS_PREV_PATH" != "1"
                    set -g _CLAW_PREV_PATH $PATH
                    set -g _CLAW_HAS_PREV_PATH 1
                end
                set -gx PATH "$_venv_bin" $PATH
            end
            continue
        end
        if test "$_key" = "PYTHONPATH"
            continue
        end
        set -gx "$_key" "$_val"
        set -ga _CLAW_ACTIVE_VARS "$_key"
    end < "$env_file"

    if test -n "$CLAW_PYTHONPATH"
        set -g _CLAW_HAS_PREV_PYTHONPATH 1
        if set -q PYTHONPATH
            set -g _CLAW_HAD_PYTHONPATH 1
            set -g _CLAW_PREV_PYTHONPATH $PYTHONPATH
            set -l _existing (string join ':' -- $PYTHONPATH)
            if test -n "$_existing"
                set -gx PYTHONPATH "$CLAW_PYTHONPATH:$_existing"
            else
                set -gx PYTHONPATH "$CLAW_PYTHONPATH"
            end
        else
            set -g _CLAW_HAD_PYTHONPATH 0
            set -gx PYTHONPATH "$CLAW_PYTHONPATH"
        end
    end
end
_claw_auto_env
"#
    .to_string()
}

/// Generates the shell hook script for the specified shell.
///
/// :param shell: Target shell name ("fish", "bash", "zsh", etc.).
/// :return: Wrapper script as a String.
///
/// # Example
///
/// ```
/// use git_claw::workflow::shell::generate_shell_hook;
///
/// let script = generate_shell_hook("bash");
/// assert!(script.contains("claw()"));
/// assert!(script.contains("command git-claw"));
///
/// let fish_script = generate_shell_hook("fish");
/// assert!(fish_script.contains("function claw"));
/// ```
pub fn generate_shell_hook(shell: &str) -> String {
    match shell.to_lowercase().as_str() {
        "fish" => generate_fish_hook(),
        _ => generate_posix_hook(),
    }
}

/// Runs the shell hook workflow, outputting the wrapper script to stdout.
///
/// :param options: Options containing the target shell.
/// :return: Result indicating success or [`WorkflowError`].
///
/// # Example
///
/// ```
/// use git_claw::workflow::shell::{run_shell_hook, ShellHookOptions};
///
/// let res = run_shell_hook(ShellHookOptions { shell: "bash" });
/// assert!(res.is_ok());
/// ```
pub fn run_shell_hook(options: ShellHookOptions) -> Result<(), WorkflowError> {
    let script = generate_shell_hook(options.shell);
    print!("{}", script);
    Ok(())
}
