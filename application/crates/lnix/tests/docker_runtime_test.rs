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
  runtime:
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
  runtime:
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
  runtime:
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
  runtime:
    docker: {}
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

#[test]
fn test_generate_accepts_phase2_docker_options_and_renders_non_root_image_support() {
    let yaml = r#"
devShell:
  runtime:
    docker:
      os: linux
      arch: arm64
      workdir: /app
      readonly: true
      user: host
      passEnv:
        - GITHUB_TOKEN
      volumes:
        - type: volume
          source: uv-cache
          target: /home/lazynix/.cache/uv
        - type: bind
          source: ~/.gitconfig
          target: /home/lazynix/.gitconfig
          readonly: true
          optional: true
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
        .success();

    let flake = fs::read_to_string(temp_dir.path().join("flake.nix")).unwrap();
    assert!(flake.contains("mkdir -p -m 1777 home/lazynix"));
    assert!(flake.contains("chmod 0666 etc/passwd etc/group"));
    assert!(flake.contains("lazynix_docker_uid="));
}

#[test]
fn test_generate_rejects_shorthand_volume_string_and_conflicting_volume_target() {
    let shorthand_yaml = r#"
devShell:
  runtime:
    docker:
      volumes:
        - "uv-cache:/home/lazynix/.cache/uv"
  package:
    stable:
      - name: bash
"#;
    let shorthand_dir = setup_test_dir_with_config(shorthand_yaml);
    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(shorthand_dir.path())
        .arg("generate")
        .assert()
        .failure();

    let conflict_yaml = r#"
devShell:
  runtime:
    docker:
      workdir: /workspace
      volumes:
        - type: volume
          source: uv-cache
          target: /workspace
  package:
    stable:
      - name: bash
"#;
    let conflict_dir = setup_test_dir_with_config(conflict_yaml);
    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(conflict_dir.path())
        .arg("generate")
        .assert()
        .failure()
        .stderr(predicate::str::contains("conflicts with docker.workdir"));
}

#[test]
fn test_docker_runtime_fails_fast_for_missing_required_bind_mount_and_warns_for_optional_and_pass_env()
 {
    let required_missing_yaml = r#"
devShell:
  runtime:
    docker:
      volumes:
        - type: bind
          source: ./missing-required-dir
          target: /data
  package:
    stable:
      - name: bash
"#;
    let required_dir = setup_test_dir_with_config(required_missing_yaml);
    lnix_cmd()
        .env("PATH", "")
        .arg("-C")
        .arg(required_dir.path())
        .arg("run")
        .arg("--")
        .arg("true")
        .assert()
        .failure()
        .stderr(predicate::str::contains("does not exist on the host"));

    let warning_yaml = r#"
devShell:
  runtime:
    docker:
      passEnv:
        - LAZYNIX_DEFINITELY_UNSET_VAR
      volumes:
        - type: bind
          source: /nonexistent-lazynix-host-path
          target: /data
          readonly: true
          optional: true
  package:
    stable:
      - name: bash
"#;
    let warning_dir = setup_test_dir_with_config(warning_yaml);
    lnix_cmd()
        .env("PATH", "")
        .env_remove("LAZYNIX_DEFINITELY_UNSET_VAR")
        .arg("-C")
        .arg(warning_dir.path())
        .arg("run")
        .arg("--")
        .arg("true")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "Warning: Docker bind mount '/nonexistent-lazynix-host-path' -> '/data'",
        ))
        .stderr(predicate::str::contains(
            "Warning: Environment variable 'LAZYNIX_DEFINITELY_UNSET_VAR' listed in docker.passEnv is not set on the host and will be skipped",
        ))
        .stderr(predicate::str::contains(
            "Warning: Optional Docker bind mount source '/nonexistent-lazynix-host-path' (target '/data') does not exist on the host and will be skipped",
        ))
        .stderr(predicate::str::contains(
            "Docker CLI ('docker') was not found",
        ));
}
