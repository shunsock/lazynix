//! `lnix run -- <cmd> | <pipe>` must see only `<cmd>`'s own stdout, so
//! every progress/status line lazynix prints itself must land on
//! stderr. These tests exercise the CLI end to end (not just the
//! presenter's unit tests) to guard against a regression reintroducing
//! `println!` for narration.

use predicates::prelude::*;

mod common;
use common::*;

/// Progress/status substrings that must never reach stdout, across
/// every command exercised below.
const PROGRESS_SUBSTRINGS: &[&str] = &[
    "Reading configuration",
    "Validating configuration",
    "Generating flake.nix",
    "flake.nix generated successfully",
    "Updating flake.lock",
    "flake.lock updated successfully",
    "Skipping flake.lock update",
    "Using existing flake.nix",
    "Running command:",
    "Running task:",
    "Running tests...",
    "Entering nix develop shell",
];

fn assert_stdout_has_no_progress_noise(stdout: &str) {
    for needle in PROGRESS_SUBSTRINGS {
        assert!(
            !stdout.contains(needle),
            "stdout leaked progress narration {needle:?}:\n{stdout}"
        );
    }
}

#[test]
fn generate_keeps_progress_narration_off_stdout() {
    let temp_dir = setup_test_dir_with_config(&config_with_packages(&["bash"], &[]));

    let output = lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .timeout(std::time::Duration::from_secs(5))
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let stdout = String::from_utf8(output).unwrap();
    assert_stdout_has_no_progress_noise(&stdout);
    assert!(temp_dir.path().join("flake.nix").exists());
}

#[test]
fn generate_check_reports_its_verdict_on_stdout_without_progress_noise() {
    let temp_dir = setup_test_dir_with_config(&config_with_packages(&["bash"], &[]));

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .timeout(std::time::Duration::from_secs(5))
        .assert()
        .success();

    let output = lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .arg("--check")
        .timeout(std::time::Duration::from_secs(5))
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let stdout = String::from_utf8(output).unwrap();
    // NOTE: the check's verdict is this command's own product.
    assert!(stdout.contains("up to date"));
    assert_stdout_has_no_progress_noise(&stdout);
}

#[test]
fn lint_keeps_progress_narration_off_stdout() {
    let temp_dir = setup_test_dir_with_config(&config_with_packages(&[], &[]));

    let output = lnix_cmd()
        .arg("-C")
        .arg(temp_dir.path())
        .arg("lint")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let stdout = String::from_utf8(output).unwrap();
    assert!(stdout.contains("No packages to validate"));
    assert_stdout_has_no_progress_noise(&stdout);
}

#[test]
fn task_list_keeps_progress_narration_off_stdout() {
    let config = config_with_tasks(&[("build", vec!["echo build"], Some("Compile"))]);
    let temp_dir = setup_test_dir_with_config(&config);

    let output = lnix_cmd()
        .arg("-C")
        .arg(temp_dir.path())
        .arg("task")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let stdout = String::from_utf8(output).unwrap();
    assert!(stdout.contains("build"));
    assert_stdout_has_no_progress_noise(&stdout);
}

#[test]
#[ignore]
fn run_pipes_only_the_wrapped_commands_stdout() {
    // NOTE: reproduces `lnix run -- echo ... | jq` seeing only
    // NOTE: echo's output; needs real nix, so ignored like others.
    let temp_dir = setup_test_dir_with_config(&config_with_packages(&["bash"], &[]));

    let output = lnix_cmd()
        .arg("-C")
        .arg(temp_dir.path())
        .arg("run")
        .arg("--")
        .arg("echo")
        .arg(r#"{"a":1}"#)
        .timeout(std::time::Duration::from_secs(60))
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let stdout = String::from_utf8(output).unwrap();
    assert_eq!(stdout, "{\"a\":1}\n");
}

#[test]
fn run_help_message_is_unaffected() {
    lnix_cmd()
        .arg("run")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Run a command"));
}
