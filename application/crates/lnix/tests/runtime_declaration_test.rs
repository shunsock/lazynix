use predicates::prelude::*;

mod common;
use common::*;

const WITHOUT_RUNTIME: &str = "devShell:\n  package:\n    stable:\n      - name: bash\n";
const DOCKER_ONLY: &str =
    "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable:\n      - name: bash\n";

/// 各コマンドの引数。PATH を空にして nix / docker が起動されないことも保証する。
const SEVEN_COMMANDS: [&[&str]; 7] = [
    &["develop"],
    &["run", "--", "true"],
    &["test"],
    &["task", "build"],
    &["generate"],
    &["update"],
    &["lint"],
];

const RUNTIME_SELECTING_COMMANDS: [&[&str]; 4] = [
    &["develop"],
    &["run", "--", "true"],
    &["test"],
    &["task", "build"],
];

#[test]
fn test_every_command_rejects_config_without_runtime_declaration() {
    for args in SEVEN_COMMANDS {
        let temp_dir = setup_test_dir_with_config(WITHOUT_RUNTIME);

        lnix_cmd()
            .env("PATH", "")
            .arg("-C")
            .arg(temp_dir.path())
            .args(args)
            .assert()
            .failure()
            .stderr(predicate::str::contains("`runtime` is missing"));

        assert!(
            !temp_dir.path().join("flake.nix").exists(),
            "{args:?} must not write flake.nix"
        );
    }
}

#[test]
fn test_nix_flag_is_rejected_when_only_docker_is_declared() {
    for args in RUNTIME_SELECTING_COMMANDS {
        let temp_dir = setup_test_dir_with_config(DOCKER_ONLY);

        let mut with_flag = vec![args[0], "--nix"];
        with_flag.extend_from_slice(&args[1..]);

        lnix_cmd()
            .env("PATH", "")
            .arg("-C")
            .arg(temp_dir.path())
            .args(&with_flag)
            .assert()
            .failure()
            .stderr(predicate::str::contains(
                "`nix` is not declared in `runtime`",
            ));

        assert!(
            !temp_dir.path().join("flake.nix").exists(),
            "{with_flag:?} must not write flake.nix"
        );
    }
}
