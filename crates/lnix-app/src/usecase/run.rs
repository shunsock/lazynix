//! `lnix run` — run a command inside the dev environment.

use lnix_domain::{
    ConfigError, DevShellDefinition, DevShellRuntime, DockerContainerConfig, validate_config,
};

use crate::deps::Deps;
use crate::error::ApplicationError;
use crate::event::UseCaseEvent;
use crate::pipeline;
use crate::runtime::{
    DevShellRuntimeOverride, emit_docker_runtime_diagnostics, prepare_docker_image_with_events,
    resolve_effective_dev_shell_runtime,
};

/// Renders `flake.nix` (unless `--no-regen` was passed) and runs
/// `cmd_args` in either `nix develop` or an isolated Docker container.
/// Returns the command's exit code.
///
/// When `regenerate == false` (`--no-regen`), `flake.nix` is never
/// overwritten and pinned versions are not re-resolved, but if
/// `lazynix.yaml` exists in the workspace its `runtime` and `docker`
/// isolation settings (`network`, `workdir`, `arch`, `ports`) are still
/// honoured so `--no-regen` never silently escapes a configured Docker
/// sandbox. If `lazynix.yaml` has been deleted (Pure Nix escape hatch),
/// `--no-regen` falls back cleanly to `DevShellRuntime::Nix` and
/// `DockerContainerConfig::default()`.
pub fn run(
    d: &Deps,
    update_lock: bool,
    regenerate: bool,
    runtime_override: Option<DevShellRuntimeOverride>,
    cmd_args: Vec<String>,
) -> Result<i32, ApplicationError> {
    if cmd_args.is_empty() {
        return Err(ApplicationError::EmptyRunCommand);
    }

    let (configured_runtime, docker_config, loaded_config) = if regenerate {
        let loaded = pipeline::load_config(d)?;
        pipeline::write_flake(d, &loaded)?;
        let configured = loaded.config.dev_shell.runtime;
        let docker_cfg = loaded.config.dev_shell.effective_docker_config();
        (configured, docker_cfg, Some(loaded.config))
    } else {
        d.reporter.report(&UseCaseEvent::UsingExistingFlake);
        load_optional_runtime_config_without_regen(d)?
    };

    pipeline::maybe_update_lock(d, update_lock)?;

    let effective_runtime =
        resolve_effective_dev_shell_runtime(runtime_override, configured_runtime);

    match effective_runtime {
        DevShellRuntime::Nix => {
            d.reporter.report(&UseCaseEvent::RunningCommand {
                argv: cmd_args.clone(),
            });
            Ok(d.nix.develop_command(&cmd_args)?)
        }
        DevShellRuntime::Docker => {
            if let Some(config) = &loaded_config {
                emit_docker_runtime_diagnostics(d, config);
            }
            let image = prepare_docker_image_with_events(d)?;
            d.reporter.report(&UseCaseEvent::RunningCommand {
                argv: cmd_args.clone(),
            });
            Ok(d.docker_container_runner
                .execute_command(&image, &docker_config, &cmd_args)?)
        }
    }
}

fn load_optional_runtime_config_without_regen(
    d: &Deps,
) -> Result<
    (
        DevShellRuntime,
        DockerContainerConfig,
        Option<DevShellDefinition>,
    ),
    ApplicationError,
> {
    match d.repo.read_config() {
        Ok(config) => {
            for diagnostic in validate_config(&config).map_err(ConfigError::from)? {
                d.reporter
                    .report(&UseCaseEvent::ConfigDiagnostic(diagnostic.to_string()));
            }
            let configured_runtime = config.dev_shell.runtime;
            let docker_config = config.dev_shell.effective_docker_config();
            Ok((configured_runtime, docker_config, Some(config)))
        }
        Err(ConfigError::NotFound(_)) => {
            Ok((DevShellRuntime::Nix, DockerContainerConfig::default(), None))
        }
        Err(other) => Err(other.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mocks::*;

    #[test]
    fn regenerates_flake_and_runs_command_in_nix_by_default() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  package:\n    stable:\n      - name: bash\n",
        ));

        let code = run(
            &m.deps(),
            false,
            true,
            None,
            vec!["echo".into(), "hi".into()],
        )
        .unwrap();

        assert_eq!(code, 0);
        assert!(m.flake_writer.written().is_some());
        assert_eq!(
            m.nix.develop_command_args().unwrap(),
            vec!["echo".to_string(), "hi".to_string()]
        );
        assert!(m.docker_container_runner.executed_command_args().is_none());
    }

    #[test]
    fn no_regen_falls_back_cleanly_when_lazynix_yaml_is_absent() {
        let m = Mocks::with_missing_config();

        let code = run(&m.deps(), false, false, None, vec!["true".into()]).unwrap();

        assert_eq!(code, 0);
        assert!(m.flake_writer.written().is_none());
        assert!(
            m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::UsingExistingFlake))
        );
    }

    #[test]
    fn no_regen_preserves_docker_runtime_and_isolation_settings_from_yaml() {
        let m = Mocks::with_config(config_from_yaml(
            r#"
devShell:
  runtime: docker
  docker:
    arch: x86_64
    workdir: /app
    network: none
  package:
    stable:
      - name: bash
"#,
        ));

        let code = run(&m.deps(), false, false, None, vec!["pytest".into()]).unwrap();

        assert_eq!(code, 0);
        assert!(
            m.flake_writer.written().is_none(),
            "--no-regen must not rewrite flake.nix"
        );
        assert!(m.nix.develop_command_args().is_none());
        assert_eq!(
            m.docker_container_runner.executed_command_args().unwrap(),
            vec!["pytest".to_string()]
        );
        let applied_cfg = m.docker_container_runner.last_docker_config().unwrap();
        assert_eq!(applied_cfg.network.as_str(), "none");
        assert_eq!(applied_cfg.workdir.as_str(), "/app");
        assert_eq!(
            applied_cfg.explicit_docker_platform().as_deref(),
            Some("linux/amd64")
        );
    }

    #[test]
    fn no_regen_with_docker_override_and_missing_yaml_uses_defaults() {
        let m = Mocks::with_missing_config();

        let code = run(
            &m.deps(),
            false,
            false,
            Some(DevShellRuntimeOverride::Docker),
            vec!["echo".into(), "isolated".into()],
        )
        .unwrap();

        assert_eq!(code, 0);
        assert!(m.flake_writer.written().is_none());
        assert_eq!(
            m.docker_container_runner.executed_command_args().unwrap(),
            vec!["echo".to_string(), "isolated".to_string()]
        );
    }

    #[test]
    fn propagates_non_zero_exit_code_from_docker_container() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime: docker\n  package:\n    stable:\n      - name: bash\n",
        ))
        .with_docker_exit_code(42);

        let code = run(&m.deps(), false, true, None, vec!["false".into()]).unwrap();

        assert_eq!(code, 42);
    }

    #[test]
    fn rejects_empty_command() {
        let m = Mocks::with_missing_config();

        let result = run(&m.deps(), false, true, None, vec![]);

        assert!(matches!(result, Err(ApplicationError::EmptyRunCommand)));
    }
}
