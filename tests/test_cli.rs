use assert_cmd::Command;
use predicates::prelude::*;

#[test]
fn test_help_flag() {
    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.arg("--help");
    cmd.assert()
        .success()
        .stdout(predicate::str::contains(
            "Deterministic git worktree orchestration engine",
        ))
        .stdout(predicate::str::contains("feature"))
        .stdout(predicate::str::contains("finish"))
        .stdout(predicate::str::contains("list"));
}

#[test]
fn test_version_flag() {
    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.arg("--version");
    cmd.assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "git-claw {}",
            env!("CARGO_PKG_VERSION")
        )));
}

#[test]
fn test_git_subcommand_transparent_claw_prefix() {
    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.args(["claw", "--help"]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains(
            "Deterministic git worktree orchestration engine",
        ))
        .stdout(predicate::str::contains("feature"));
}

#[test]
fn test_invalid_subcommand() {
    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.arg("invalid-subcommand");
    cmd.assert().failure().code(2);
}

#[test]
fn test_feature_start_help() {
    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.args(["feature", "start", "--help"]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("Create and start a new worktree"))
        .stdout(predicate::str::contains("<NAME>"))
        .stdout(predicate::str::contains("--cd"));
}

#[test]
fn test_spike_start_help() {
    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.args(["spike", "start", "--help"]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains(
            "Create and start a new spike worktree",
        ))
        .stdout(predicate::str::contains("<NAME>"))
        .stdout(predicate::str::contains("--cd"));
}

#[test]
fn test_list_command_stub() {
    let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
    cmd.arg("list");
    cmd.assert().success();
}

#[test]
fn test_help_does_not_leak_doctests() {
    use clap::CommandFactory;
    use git_claw::cli::Cli;

    fn assert_clean_help(cmd: &mut clap::Command, path: &str) {
        let help = cmd.render_long_help().to_string();
        for forbidden in ["# Examples", "try_parse_from_args", "```"] {
            assert!(
                !help.contains(forbidden),
                "Help output for `{path}` leaked doctest token `{forbidden}`:\n{help}"
            );
        }
        let sub_names: Vec<String> = cmd
            .get_subcommands()
            .map(|s| s.get_name().to_string())
            .collect();
        for name in sub_names {
            if let Some(sub) = cmd.find_subcommand_mut(&name) {
                let child_path = format!("{path} {name}");
                assert_clean_help(sub, &child_path);
            }
        }
    }

    let mut root = Cli::command();
    assert_clean_help(&mut root, "git-claw");

    let mut bin_cmd = Command::cargo_bin("git-claw").expect("binary exists");
    bin_cmd.arg("--help");
    bin_cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("# Examples").not())
        .stdout(predicate::str::contains("try_parse_from_args").not())
        .stdout(predicate::str::contains("```").not());
}

#[test]
fn test_pr_help_and_aliases() {
    for sub in ["pr", "pull-request", "mr"] {
        let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
        cmd.args([sub, "--help"]);
        cmd.assert()
            .success()
            .stdout(predicate::str::contains("create"))
            .stdout(predicate::str::contains("status"))
            .stdout(predicate::str::contains("sync"))
            .stdout(predicate::str::contains("merge"))
            .stdout(predicate::str::contains("open"));
    }

    let mut create_cmd = Command::cargo_bin("git-claw").expect("binary exists");
    create_cmd.args(["pr", "create", "--help"]);
    create_cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("--draft"))
        .stdout(predicate::str::contains("--title"))
        .stdout(predicate::str::contains("--json"));

    let mut merge_cmd = Command::cargo_bin("git-claw").expect("binary exists");
    merge_cmd.args(["pr", "merge", "--help"]);
    merge_cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("--squash"))
        .stdout(predicate::str::contains("--rebase"))
        .stdout(predicate::str::contains("--merge"))
        .stdout(predicate::str::contains("--keep-remote"));
}

#[test]
fn test_pr_cli_arg_parsing_and_merge_strategy_conflicts() {
    use git_claw::cli::{Cli, Commands, PrAction};

    let parsed = Cli::try_parse_from_args([
        "git-claw", "claw", "mr", "create", "auth", "--title", "Add auth", "--draft", "--json",
    ])
    .expect("parses mr create");
    assert!(matches!(
        parsed.command,
        Some(Commands::Pr {
            action: PrAction::Create {
                name: Some(_),
                draft: true,
                json: true,
                ..
            }
        })
    ));

    let conflict = Cli::try_parse_from_args(["git-claw", "pr", "merge", "--squash", "--rebase"]);
    assert!(conflict.is_err());
}

#[test]
fn test_issue_help_and_aliases() {
    for sub in ["issue", "issues"] {
        let mut cmd = Command::cargo_bin("git-claw").expect("binary exists");
        cmd.args([sub, "--help"]);
        cmd.assert()
            .success()
            .stdout(predicate::str::contains("list"))
            .stdout(predicate::str::contains("view"))
            .stdout(predicate::str::contains("start"))
            .stdout(predicate::str::contains("# Examples").not());
    }

    let mut list_cmd = Command::cargo_bin("git-claw").expect("binary exists");
    list_cmd.args(["issue", "list", "--help"]);
    list_cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("--mine"))
        .stdout(predicate::str::contains("--label"))
        .stdout(predicate::str::contains("--limit"))
        .stdout(predicate::str::contains("--json"));

    let mut view_cmd = Command::cargo_bin("git-claw").expect("binary exists");
    view_cmd.args(["issue", "view", "--help"]);
    view_cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("<NUMBER>"))
        .stdout(predicate::str::contains("--web"))
        .stdout(predicate::str::contains("--json"));

    let mut start_cmd = Command::cargo_bin("git-claw").expect("binary exists");
    start_cmd.args(["issue", "start", "--help"]);
    start_cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("<NUMBER>"))
        .stdout(predicate::str::contains("--type"))
        .stdout(predicate::str::contains("--name"))
        .stdout(predicate::str::contains("--isolated"))
        .stdout(predicate::str::contains("--cd"))
        .stdout(predicate::str::contains("--force"))
        .stdout(predicate::str::contains("--json"));
}

#[test]
fn test_issue_cli_arg_parsing() {
    use git_claw::cli::{Cli, Commands, IssueAction};

    let list = Cli::try_parse_from_args([
        "git-claw", "claw", "issues", "list", "--mine", "-l", "bug", "--limit", "15", "--json",
    ])
    .expect("parses issues list");
    assert!(matches!(
        list.command,
        Some(Commands::Issue {
            action: IssueAction::List {
                mine: true,
                label: Some(_),
                limit: 15,
                json: true,
                ..
            }
        })
    ));

    let view = Cli::try_parse_from_args(["git-claw", "issue", "view", "42", "--web", "--json"])
        .expect("parses issue view");
    assert!(matches!(
        view.command,
        Some(Commands::Issue {
            action: IssueAction::View {
                number: 42,
                web: true,
                json: true,
                ..
            }
        })
    ));

    let start = Cli::try_parse_from_args([
        "git-claw",
        "issue",
        "start",
        "--type",
        "bugfix",
        "42",
        "--name",
        "custom-wt",
        "--isolated",
        "--cd",
        "--force",
        "--remote",
        "upstream",
        "--json",
    ])
    .expect("parses issue start");
    assert!(matches!(
        start.command,
        Some(Commands::Issue {
            action: IssueAction::Start {
                number: 42,
                branch_type: Some(_),
                name: Some(_),
                isolated: true,
                cd: true,
                force: true,
                remote: Some(_),
                json: true,
            }
        })
    ));

    let bad_type =
        Cli::try_parse_from_args(["git-claw", "issue", "start", "42", "--type", "spike"]);
    assert!(bad_type.is_err());
}

#[test]
fn test_pr_review_subcommands_help_and_arg_parsing() {
    use git_claw::cli::{Cli, Commands, PrAction};

    let mut pr_help = Command::cargo_bin("git-claw").expect("binary exists");
    pr_help.args(["pr", "--help"]);
    pr_help
        .assert()
        .success()
        .stdout(predicate::str::contains("list"))
        .stdout(predicate::str::contains("checkout"))
        .stdout(predicate::str::contains("approve"))
        .stdout(predicate::str::contains("# Examples").not());

    for sub in ["list", "checkout", "approve"] {
        let mut sub_help = Command::cargo_bin("git-claw").expect("binary exists");
        sub_help.args(["pr", sub, "--help"]);
        sub_help
            .assert()
            .success()
            .stdout(predicate::str::contains("# Examples").not());
    }

    let mut merge_help = Command::cargo_bin("git-claw").expect("binary exists");
    merge_help.args(["pr", "merge", "--help"]);
    merge_help
        .assert()
        .success()
        .stdout(predicate::str::contains("Worktree name or PR/MR number"));

    let list = Cli::try_parse_from_args([
        "git-claw", "pr", "list", "--state", "merged", "--limit", "10", "--json",
    ])
    .expect("parses pr list");
    assert!(matches!(
        list.command,
        Some(Commands::Pr {
            action: PrAction::List {
                ref state,
                limit: 10,
                json: true,
                ..
            }
        }) if state == "merged"
    ));

    let bad_state = Cli::try_parse_from_args(["git-claw", "pr", "list", "--state", "bogus"]);
    assert!(bad_state.is_err());

    let checkout = Cli::try_parse_from_args([
        "git-claw",
        "mr",
        "checkout",
        "21",
        "--name",
        "review-21",
        "--isolated",
        "--cd",
        "--remote",
        "upstream",
        "--json",
    ])
    .expect("parses pr checkout");
    assert!(matches!(
        checkout.command,
        Some(Commands::Pr {
            action: PrAction::Checkout {
                number: 21,
                name: Some(_),
                isolated: true,
                cd: true,
                remote: Some(_),
                json: true,
            }
        })
    ));

    let approve =
        Cli::try_parse_from_args(["git-claw", "pr", "approve", "#21", "-c", "LGTM", "--json"])
            .expect("parses pr approve");
    assert!(matches!(
        approve.command,
        Some(Commands::Pr {
            action: PrAction::Approve {
                name: Some(_),
                comment: Some(_),
                json: true,
                ..
            }
        })
    ));
}
