//! `lnix develop` — generate the flake and enter the dev shell.

use lnix_domain::{DevShellRuntimeOverride, SelectedRuntime};

use crate::deps::Deps;
use crate::error::ApplicationError;
use crate::event::UseCaseEvent;
use crate::pipeline;
use crate::runtime::{
    emit_docker_runtime_diagnostics, prepare_docker_image_with_events,
    resolve_docker_runtime_options_with_events,
};

/// Renders `flake.nix`, optionally updates the lock, and enters either
/// `nix develop` or an isolated Docker DevShell container.
pub fn develop(
    d: &Deps,
    update_lock: bool,
    runtime_override: Option<DevShellRuntimeOverride>,
) -> Result<i32, ApplicationError> {
    let (loaded, selected_runtime) = pipeline::load_config_with_runtime(d, runtime_override)?;
    pipeline::write_flake(d, &loaded)?;
    pipeline::maybe_update_lock(d, update_lock)?;

    match selected_runtime {
        SelectedRuntime::Nix => {
            d.reporter.report(&UseCaseEvent::EnteringDevelopShell);
            d.nix.develop()?;
        }
        SelectedRuntime::Docker(docker_config) => {
            emit_docker_runtime_diagnostics(d, &loaded.config);
            let resolved_options = resolve_docker_runtime_options_with_events(d, &docker_config)?;
            let image = prepare_docker_image_with_events(d)?;
            d.reporter.report(&UseCaseEvent::EnteringDockerDevelopShell);
            d.docker_container_runner.enter_interactive_shell(
                &image,
                &docker_config,
                &resolved_options,
            )?;
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mocks::*;
    use lnix_domain::{ConfigError, DockerExecutionError, RuntimeSelectionError};

    #[test]
    fn writes_flake_and_enters_nix_shell_by_default() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        ));

        let code = develop(&m.deps(), false, None).unwrap();

        assert_eq!(code, 0);
        assert!(m.flake_writer.written().unwrap().contains("bash"));
        assert_eq!(m.nix.develop_calls(), 1);
        assert_eq!(m.docker_container_runner.enter_shell_calls(), 0);
        assert!(
            m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::FlakeGenerated))
        );
        assert!(
            m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::LockUpdateSkipped))
        );
    }

    #[test]
    fn updates_lock_when_requested() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        ));

        let code = develop(&m.deps(), true, None).unwrap();

        assert_eq!(code, 0);
        assert_eq!(m.nix.flake_update_calls(), 1);
        assert!(
            m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::LockUpdated))
        );
    }

    #[test]
    fn missing_config_short_circuits_before_any_side_effect() {
        let m = Mocks::with_missing_config();

        let result = develop(&m.deps(), false, None);

        assert!(matches!(
            result,
            Err(ApplicationError::Config(ConfigError::NotFound(_)))
        ));
        assert!(m.flake_writer.written().is_none());
        assert_eq!(m.nix.develop_calls(), 0);
    }

    #[test]
    fn missing_dotenv_fails_before_writing_flake() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n  env:\n    dotenv:\n      - .env\n",
        ))
        .with_missing_env_files();

        let result = develop(&m.deps(), false, None);

        assert!(matches!(
            result,
            Err(ApplicationError::Config(ConfigError::DotenvFileNotFound(_)))
        ));
        assert!(m.flake_writer.written().is_none());
    }

    #[test]
    fn missing_optional_dotenv_does_not_fail() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n  env:\n    dotenv:\n      - path: .env.local\n        optional: true\n",
        ))
        .with_missing_env_files();

        let result = develop(&m.deps(), false, None);

        assert!(result.is_ok());
        assert!(m.flake_writer.written().is_some());
    }

    #[test]
    fn resolves_pinned_packages_and_renders_them_into_flake() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n    pinned:\n      - name: go\n        version: \"1.21.13\"\n",
        ));

        develop(&m.deps(), false, None).unwrap();

        let written = m
            .flake_writer
            .written()
            .expect("flake.nix should be written");
        assert!(written.contains("e607cb5"));
        assert!(written.contains("go_1_21"));
    }

    #[test]
    fn emits_config_diagnostic_for_empty_package_list() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable: []\n",
        ));

        develop(&m.deps(), false, None).unwrap();

        assert!(m.reporter.events().iter().any(|e| matches!(
            e,
            UseCaseEvent::ConfigDiagnostic(msg) if msg.contains("packages specified")
        )));
    }

    #[test]
    fn enters_docker_shell_when_yaml_runtime_is_docker() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker:\n      workdir: /app\n  package:\n    stable:\n      - name: bash\n",
        ));

        let code = develop(&m.deps(), false, None).unwrap();

        assert_eq!(code, 0);
        assert_eq!(m.nix.develop_calls(), 0);
        assert_eq!(m.docker_container_runner.prepare_calls(), 1);
        assert_eq!(m.docker_container_runner.enter_shell_calls(), 1);
        assert_eq!(
            m.docker_container_runner
                .last_docker_config()
                .unwrap()
                .workdir
                .as_str(),
            "/app"
        );
        assert!(
            m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::EnteringDockerDevelopShell))
        );
    }

    #[test]
    fn cli_docker_override_switches_nix_config_into_docker_and_emits_unmounted_diagnostics() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    default: nix\n    nix: {}\n    docker: {}\n  package:\n    stable:\n      - name: bash\n  env:\n    dotenv:\n      - /etc/host.env\n  shellAlias:\n    - ~/.bash_aliases\n",
        ));

        let code = develop(&m.deps(), false, Some(DevShellRuntimeOverride::Docker)).unwrap();

        assert_eq!(code, 0);
        assert_eq!(m.nix.develop_calls(), 0);
        assert_eq!(m.docker_container_runner.enter_shell_calls(), 1);
        assert!(m.reporter.events().iter().any(|e| matches!(
            e,
            UseCaseEvent::ConfigDiagnostic(msg) if msg.contains("/etc/host.env")
        )));
        assert!(m.reporter.events().iter().any(|e| matches!(
            e,
            UseCaseEvent::ConfigDiagnostic(msg) if msg.contains("~/.bash_aliases")
        )));
    }

    #[test]
    fn docker_runtime_warns_when_ports_are_discarded_by_network_none() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker:\n      network: none\n      ports:\n        - \"8080:8080\"\n  package:\n    stable:\n      - name: bash\n",
        ));

        let code = develop(&m.deps(), false, None).unwrap();

        assert_eq!(code, 0);
        assert!(m.reporter.events().iter().any(|e| matches!(
            e,
            UseCaseEvent::ConfigDiagnostic(msg)
                if msg.contains("8080:8080") && msg.contains("'none'")
        )));
    }

    #[test]
    fn nix_runtime_does_not_warn_about_discarded_docker_ports() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    default: nix\n    nix: {}\n    docker:\n      network: none\n      ports:\n        - \"8080:8080\"\n  package:\n    stable:\n      - name: bash\n",
        ));

        develop(&m.deps(), false, None).unwrap();

        assert!(
            !m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::ConfigDiagnostic(_)))
        );
    }

    #[test]
    fn cli_nix_override_switches_docker_config_back_to_native_nix_without_docker_warnings() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    default: docker\n    nix: {}\n    docker: {}\n  package:\n    stable:\n      - name: bash\n  shellAlias:\n    - ~/.bash_aliases\n",
        ));

        let code = develop(&m.deps(), false, Some(DevShellRuntimeOverride::Nix)).unwrap();

        assert_eq!(code, 0);
        assert_eq!(m.nix.develop_calls(), 1);
        assert_eq!(m.docker_container_runner.prepare_calls(), 0);
        assert!(
            !m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::ConfigDiagnostic(_)))
        );
    }

    #[test]
    fn nix_override_on_docker_only_config_fails_before_any_side_effect() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable: []\n    pinned:\n      - name: go\n        version: \"1.21.13\"\n  test:\n    - cargo test\n  task:\n    greet:\n      commands:\n        - echo hi\n",
        ));

        let result = develop(&m.deps(), true, Some(DevShellRuntimeOverride::Nix));

        assert!(matches!(
            result,
            Err(ApplicationError::RuntimeSelection(
                RuntimeSelectionError::NixNotDeclared
            ))
        ));
        m.assert_nothing_happened();
    }

    #[test]
    fn docker_prepare_failure_short_circuits_before_entering_container() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable:\n      - name: bash\n",
        ))
        .with_failing_docker_prepare();

        let result = develop(&m.deps(), false, None);

        assert!(matches!(
            result,
            Err(ApplicationError::Docker(
                DockerExecutionError::DockerCliNotFound
            ))
        ));
        assert_eq!(m.docker_container_runner.enter_shell_calls(), 0);
    }

    #[test]
    fn docker_runtime_warns_for_host_bind_mount_outside_workspace_and_missing_pass_env() {
        let m = Mocks::with_config(config_from_yaml(
            r#"
devShell:
  runtime:
    docker:
      passEnv:
        - MISSING_SECRET
      volumes:
        - type: bind
          source: ~/.gitconfig
          target: /home/lazynix/.gitconfig
          readonly: true
          optional: true
  package:
    stable:
      - name: bash
"#,
        ))
        .with_docker_resolve_diagnostics(vec![
            lnix_domain::Diagnostic::DockerMissingPassEnv("MISSING_SECRET".to_string()),
        ]);

        let code = develop(&m.deps(), false, None).unwrap();

        assert_eq!(code, 0);
        assert!(m.reporter.events().iter().any(|e| matches!(
            e,
            UseCaseEvent::ConfigDiagnostic(msg) if msg.contains("~/.gitconfig")
        )));
        assert!(m.reporter.events().iter().any(|e| matches!(
            e,
            UseCaseEvent::ConfigDiagnostic(msg) if msg.contains("MISSING_SECRET")
        )));
    }

    #[test]
    fn docker_resolve_options_failure_short_circuits_before_preparing_image() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable:\n      - name: bash\n",
        ))
        .with_failing_docker_resolve_options();

        let result = develop(&m.deps(), false, None);

        assert!(matches!(
            result,
            Err(ApplicationError::Docker(
                DockerExecutionError::BindMountSourceNotFound { .. }
            ))
        ));
        assert_eq!(m.docker_container_runner.prepare_calls(), 0);
        assert_eq!(m.docker_container_runner.enter_shell_calls(), 0);
    }
}
