use predicates::prelude::*;

mod common;
use common::*;

#[test]
fn test_generate_help_message() {
    lnix_cmd()
        .arg("generate")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Generate flake.nix"));
}

#[test]
fn test_generate_missing_config_file() {
    let temp_dir = setup_test_dir();

    lnix_cmd()
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .assert()
        .failure()
        .stderr(predicate::str::contains("lazynix.yaml"));
}

#[test]
fn test_generate_invalid_yaml_syntax() {
    let temp_dir = setup_test_dir_with_config(&invalid_yaml_config());

    lnix_cmd()
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .assert()
        .failure();
}

#[test]
fn test_generate_writes_flake_nix_without_nix_subprocess() {
    let temp_dir = setup_test_dir_with_config(&config_with_packages(&["bash"], &[]));

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .timeout(std::time::Duration::from_secs(5))
        .assert()
        .success();

    assert!(temp_dir.path().join("flake.nix").exists());
}

#[test]
fn test_generate_succeeds_without_package_section() {
    let temp_dir = setup_test_dir_with_config(
        "devShell:\n  runtime:\n    nix: {}\n  shellHook:\n    - echo hi\n",
    );

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .timeout(std::time::Duration::from_secs(5))
        .assert()
        .success();

    let flake = std::fs::read_to_string(temp_dir.path().join("flake.nix")).unwrap();
    assert!(flake.contains("# No packages specified"));
}

#[test]
fn test_generate_check_help_message() {
    lnix_cmd()
        .arg("generate")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("--check"));
}

#[test]
fn test_generate_check_fails_when_flake_is_missing() {
    let temp_dir = setup_test_dir_with_config(&config_with_packages(&["bash"], &[]));

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .arg("--check")
        .timeout(std::time::Duration::from_secs(5))
        .assert()
        .failure();

    assert!(!temp_dir.path().join("flake.nix").exists());
}

#[test]
fn test_generate_check_succeeds_when_flake_is_up_to_date() {
    let temp_dir = setup_test_dir_with_config(&config_with_packages(&["bash"], &[]));

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .timeout(std::time::Duration::from_secs(5))
        .assert()
        .success();

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .arg("--check")
        .timeout(std::time::Duration::from_secs(5))
        .assert()
        .success();
}

#[test]
fn test_generate_check_fails_and_leaves_flake_untouched_when_out_of_date() {
    let temp_dir = setup_test_dir_with_config(&config_with_packages(&["bash"], &[]));

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .timeout(std::time::Duration::from_secs(5))
        .assert()
        .success();

    let flake_path = temp_dir.path().join("flake.nix");
    let original_flake = std::fs::read_to_string(&flake_path).unwrap();

    // NOTE: edits lazynix.yaml without regenerating flake.nix, the
    // NOTE: "forgot to regenerate" scenario this flag guards against.
    std::fs::write(
        temp_dir.path().join("lazynix.yaml"),
        config_with_packages(&["bash", "vim"], &[]),
    )
    .unwrap();

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .arg("--check")
        .timeout(std::time::Duration::from_secs(5))
        .assert()
        .failure()
        .stdout(predicate::str::contains("out of date"));

    let flake_after = std::fs::read_to_string(&flake_path).unwrap();
    assert_eq!(
        original_flake, flake_after,
        "generate --check must never write flake.nix"
    );
}

#[test]
fn test_generate_rejects_duplicate_package_without_writing_flake() {
    let temp_dir = setup_test_dir_with_config(
        "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: ripgrep\n    unstable:\n      - name: ripgrep\n",
    );

    lnix_cmd()
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "Package 'ripgrep' is declared more than once (stable, unstable)",
        ));

    assert!(!temp_dir.path().join("flake.nix").exists());
}
