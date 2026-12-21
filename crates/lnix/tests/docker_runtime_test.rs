use predicates::prelude::*;
use std::fs;

mod common;
use common::*;

#[test]
fn test_runtime_flags_appear_in_subcommand_help() {
    for subcommand in ["develop", "run", "test", "task"] {
        lnix_cmd()
            .arg(subcommand)
            .arg("--help")
            .assert()
            .success()
            .stdout(predicate::str::contains("--docker"))
            .stdout(predicate::str::contains("--nix"));
    }
}

#[test]
fn test_docker_and_nix_flags_are_mutually_exclusive() {
    lnix_cmd()
        .arg("develop")
        .arg("--docker")
        .arg("--nix")
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot be used with"));

    lnix_cmd()
        .arg("run")
        .arg("--docker")
        .arg("--nix")
        .arg("echo")
        .arg("hi")
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot be used with"));

    lnix_cmd()
        .arg("test")
        .arg("--docker")
        .arg("--nix")
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot be used with"));

    lnix_cmd()
        .arg("task")
        .arg("--docker")
        .arg("--nix")
        .arg("fmt")
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot be used with"));
}

#[test]
fn test_generate_renders_docker_image_with_explicit_arch_and_workdir() {
    let yaml = r#"
devShell:
  runtime: docker
  docker:
    os: linux
    arch: arm64
    workdir: /app
    network: none
    ports:
      - "8080:8080"
  package:
    stable:
      - name: python312
"#;
    let temp_dir = setup_test_dir_with_config(yaml);

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .assert()
        .success();

    let flake = fs::read_to_string(temp_dir.path().join("flake.nix")).unwrap();
    assert!(flake.contains("packages.docker = stablePackages.dockerTools.buildLayeredImage"));
    assert!(flake.contains("lazynixDockerTargetSystem = \"aarch64-linux\";"));
    assert!(flake.contains("architecture = \"arm64\";"));
    assert!(flake.contains("#!${lazynixDockerStablePackages.bashInteractive}/bin/bash"));
    assert!(flake.contains("WorkingDir = \"/app\";"));
    assert!(flake.contains("lazynixDockerStablePackages.python312"));
}

#[test]
fn test_generate_rejects_unsupported_docker_os_with_clear_error() {
    let yaml = r#"
devShell:
  docker:
    os: darwin
  package:
    stable:
      - name: bash
"#;
    let temp_dir = setup_test_dir_with_config(yaml);

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .assert()
        .failure()
        .stderr(predicate::str::contains("Unsupported Docker target OS"));
}

#[test]
fn test_generate_rejects_invalid_docker_arch_with_clear_error() {
    let yaml = r#"
devShell:
  docker:
    arch: sparc64
  package:
    stable:
      - name: bash
"#;
    let temp_dir = setup_test_dir_with_config(yaml);

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("generate")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "Invalid Docker target architecture",
        ));
}

#[test]
fn test_docker_runtime_reports_missing_docker_cli_when_path_is_empty() {
    let yaml = r#"
devShell:
  runtime: docker
  package:
    stable:
      - name: bash
"#;
    let temp_dir = setup_test_dir_with_config(yaml);

    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(temp_dir.path())
        .arg("run")
        .arg("--")
        .arg("true")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "Docker CLI ('docker') was not found",
        ));
}
