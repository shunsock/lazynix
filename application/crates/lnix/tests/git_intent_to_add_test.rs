//! `flake.nix` written inside a fresh `git init` repository must become
//! visible to Nix immediately, without the user running `git add`
//! themselves. Nix refuses to read an untracked file in a Git work
//! tree, so lazynix runs `git add --intent-to-add` on its own output.

use predicates::prelude::*;
use std::process::Command as StdCommand;

mod common;
use common::*;

fn init_git_repo(dir: &std::path::Path) {
    StdCommand::new("git")
        .arg("init")
        .arg("--quiet")
        .current_dir(dir)
        .status()
        .expect("git init should run");
}

fn git_status_porcelain(dir: &std::path::Path) -> String {
    let output = StdCommand::new("git")
        .arg("status")
        .arg("--porcelain=v1")
        .current_dir(dir)
        .output()
        .expect("git status should run");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn init_registers_flake_nix_as_intent_to_add_in_a_fresh_git_repo() {
    let temp_dir = setup_test_dir();
    init_git_repo(temp_dir.path());

    lnix_cmd()
        .current_dir(temp_dir.path())
        .arg("init")
        .assert()
        .success();

    // NOTE: intent-to-add shows as `A ` in porcelain status, not `??`
    let status = git_status_porcelain(temp_dir.path());
    assert!(
        status
            .lines()
            .any(|line| line.ends_with("flake.nix") && !line.starts_with("??")),
        "expected flake.nix to be registered with git, got status:\n{status}"
    );
}

#[test]
fn generate_registers_flake_nix_as_intent_to_add_in_a_fresh_git_repo() {
    let temp_dir = setup_test_dir_with_config(&minimal_config());
    init_git_repo(temp_dir.path());

    lnix_cmd()
        .current_dir(temp_dir.path())
        .arg("generate")
        .assert()
        .success()
        // NOTE: this is progress narration, not generate's product
        // NOTE: (the written flake.nix), so it belongs on stderr.
        .stdout(predicate::str::contains("git add --intent-to-add").not())
        .stderr(predicate::str::contains("git add --intent-to-add"));

    let status = git_status_porcelain(temp_dir.path());
    assert!(
        status
            .lines()
            .any(|line| line.ends_with("flake.nix") && !line.starts_with("??")),
        "expected flake.nix to be registered with git, got status:\n{status}"
    );
}

#[test]
fn generate_is_a_no_op_outside_a_git_repository() {
    let temp_dir = setup_test_dir_with_config(&minimal_config());

    lnix_cmd()
        .current_dir(temp_dir.path())
        .arg("generate")
        .assert()
        .success()
        .stdout(predicate::str::contains("git add --intent-to-add").not());
}

#[test]
fn generate_does_not_re_announce_an_already_tracked_flake_nix() {
    let temp_dir = setup_test_dir_with_config(&minimal_config());
    init_git_repo(temp_dir.path());

    lnix_cmd()
        .current_dir(temp_dir.path())
        .arg("generate")
        .assert()
        .success();

    // NOTE: intent-to-add already counts as tracked for the 2nd run.
    lnix_cmd()
        .current_dir(temp_dir.path())
        .arg("generate")
        .assert()
        .success()
        .stdout(predicate::str::contains("git add --intent-to-add").not());
}
