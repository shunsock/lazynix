use predicates::prelude::*;

mod common;
use common::*;

#[test]
fn test_update_help_message() {
    lnix_cmd()
        .arg("update")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("update flake.lock"));
}

#[test]
fn test_update_regenerates_flake_nix_when_it_does_not_exist() {
    let temp_dir = setup_test_dir_with_config(&config_with_packages(&["bash"], &[]));
    assert!(!temp_dir.path().join("flake.nix").exists());

    // NOTE: `nix flake update` may fail here (no network/nix in CI)
    let _ = lnix_cmd()
        .arg("-C")
        .arg(temp_dir.path())
        .arg("update")
        .timeout(std::time::Duration::from_secs(30))
        .assert();

    assert!(temp_dir.path().join("flake.nix").exists());
}

#[test]
fn test_update_fails_without_lazynix_yaml() {
    let temp_dir = setup_test_dir();

    lnix_cmd()
        .arg("-C")
        .arg(temp_dir.path())
        .arg("update")
        .assert()
        .failure()
        .stderr(predicate::str::contains("lazynix.yaml"));
}

#[test]
#[ignore]
fn test_update_updates_flake_lock() {
    let temp_dir = setup_test_dir_with_config(&config_with_packages(&["bash"], &[]));

    lnix_cmd()
        .arg("-C")
        .arg(temp_dir.path())
        .arg("update")
        .timeout(std::time::Duration::from_secs(30))
        .assert()
        .success();

    assert!(temp_dir.path().join("flake.lock").exists());
}
