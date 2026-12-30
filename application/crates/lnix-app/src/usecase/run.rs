//! `lnix run` — run a command inside the dev environment.

use lnix_domain::{
    ConfigError, DevShellDefinition, DevShellRuntimeOverride, DockerContainerConfig,
    SelectedRuntime, validate_config,
};

use crate::deps::Deps;
use crate::error::ApplicationError;
use crate::event::UseCaseEvent;
use crate::pipeline;
use crate::runtime::{
    emit_docker_runtime_diagnostics, prepare_docker_image_with_events,
    resolve_docker_runtime_options_with_events,
};

/// Renders `flake.nix` (unless `--no-regen` was passed) and runs
/// `cmd_args` in either `nix develop` or an isolated Docker container.
/// Returns the command's exit code.
///
/// When `regenerate == false` (`--no-regen`), `flake.nix` is never
/// overwritten and pinned versions are not re-resolved. `lazynix.yaml`
/// is still read when present so its `runtime` and `docker` isolation
/// settings (`network`, `workdir`, `arch`, `ports`) are honoured and
/// `--no-regen` never silently escapes a configured Docker sandbox; an
/// unreadable `lazynix.yaml` is therefore an error, and so is an override
/// naming a runtime the yaml does not declare. Only a deleted
/// `lazynix.yaml` selects the runtime with
/// [`SelectedRuntime::without_config`] (Pure Nix escape hatch).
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

    let (definition, selected_runtime) = if regenerate {
        let (loaded, selected_runtime) = pipeline::load_config_with_runtime(d, runtime_override)?;
        pipeline::write_flake(d, &loaded)?;
        (Some(loaded.config), selected_runtime)
    } else {
        d.reporter.report(&UseCaseEvent::UsingExistingFlake);
        load_existing_config_with_runtime(d, runtime_override)?
    };

    pipeline::maybe_update_lock(d, update_lock)?;

    match selected_runtime {
        SelectedRuntime::Nix => {
            d.reporter.report(&UseCaseEvent::RunningCommand {
                argv: cmd_args.clone(),
            });
            Ok(d.nix.develop_command(&cmd_args)?)
        }
        SelectedRuntime::Docker(docker_config) => {
            run_in_docker(d, definition.as_ref(), &docker_config, &cmd_args)
        }
    }
}

/// Runs `cmd_args` in an isolated Docker container and returns its exit code.
///
/// Docker runtime diagnostics are emitted only when a definition exists.
/// With `--no-regen` and no `lazynix.yaml` there is no definition, so
/// there is nothing to diagnose.
fn run_in_docker(
    d: &Deps,
    definition: Option<&DevShellDefinition>,
    docker_config: &DockerContainerConfig,
    cmd_args: &[String],
) -> Result<i32, ApplicationError> {
    if let Some(config) = definition {
        emit_docker_runtime_diagnostics(d, config);
    }
    let resolved_options = resolve_docker_runtime_options_with_events(d, docker_config)?;
    let image = prepare_docker_image_with_events(d)?;
    d.reporter.report(&UseCaseEvent::RunningCommand {
        argv: cmd_args.to_vec(),
    });
    Ok(d.docker_container_runner.execute_command(
        &image,
        docker_config,
        &resolved_options,
        cmd_args,
    )?)
}

/// Reads `lazynix.yaml` for `--no-regen` and selects the runtime.
///
/// Returns `None` with [`SelectedRuntime::without_config`] when the file
/// is absent. Otherwise returns the config together with the runtime it
/// selects under `runtime_override`; the yaml is always read so that an
/// override cannot bypass the declared runtimes.
fn load_existing_config_with_runtime(
    d: &Deps,
    runtime_override: Option<DevShellRuntimeOverride>,
) -> Result<(Option<DevShellDefinition>, SelectedRuntime), ApplicationError> {
    match d.repo.read_config() {
        Ok(config) => {
            for diagnostic in validate_config(&config).map_err(ConfigError::from)? {
                d.reporter
                    .report(&UseCaseEvent::ConfigDiagnostic(diagnostic.to_string()));
            }
            let selected_runtime = config.dev_shell.select_runtime(runtime_override)?;
            Ok((Some(config), selected_runtime))
        }
        Err(ConfigError::NotFound(_)) => {
            Ok((None, SelectedRuntime::without_config(runtime_override)))
        }
        Err(other) => Err(other.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mocks::*;
    use lnix_domain::RuntimeSelectionError;

    #[test]
    fn regenerates_flake_and_runs_command_in_nix_by_default() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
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
    fn no_regen_update_reads_docker_yaml_updates_lock_and_runs_in_docker() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable:\n      - name: bash\n",
        ));

        let code = run(&m.deps(), true, false, None, vec!["pytest".into()]).unwrap();

        assert_eq!(code, 0);
        assert_eq!(m.nix.flake_update_calls(), 1);
        assert!(m.docker_container_runner.executed_command_args().is_some());
        assert!(m.nix.develop_command_args().is_none());
    }

    #[test]
    fn no_regen_preserves_docker_runtime_and_isolation_settings_from_yaml() {
        let m = Mocks::with_config(config_from_yaml(
            r#"
devShell:
  runtime:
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
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable:\n      - name: bash\n",
        ))
        .with_docker_exit_code(42);

        let code = run(&m.deps(), false, true, None, vec!["false".into()]).unwrap();

        assert_eq!(code, 42);
    }

    #[test]
    fn no_regen_with_nix_override_rejects_unreadable_lazynix_yaml() {
        let m = Mocks::with_unparseable_config();

        let result = run(
            &m.deps(),
            false,
            false,
            Some(DevShellRuntimeOverride::Nix),
            vec!["true".into()],
        );

        assert!(matches!(result, Err(ApplicationError::Config(_))));
        m.assert_nothing_happened();
    }

    #[test]
    fn no_regen_nix_override_on_docker_only_config_fails_before_any_side_effect() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable: []\n    pinned:\n      - name: go\n        version: \"1.21.13\"\n  test:\n    - cargo test\n  task:\n    greet:\n      commands:\n        - echo hi\n",
        ));

        let result = run(
            &m.deps(),
            true,
            false,
            Some(DevShellRuntimeOverride::Nix),
            vec!["true".into()],
        );

        assert!(matches!(
            result,
            Err(ApplicationError::RuntimeSelection(
                RuntimeSelectionError::NixNotDeclared
            ))
        ));
        m.assert_nothing_happened();
    }

    #[test]
    fn regenerating_nix_override_on_docker_only_config_fails_before_any_side_effect() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable: []\n    pinned:\n      - name: go\n        version: \"1.21.13\"\n  test:\n    - cargo test\n  task:\n    greet:\n      commands:\n        - echo hi\n",
        ));

        let result = run(
            &m.deps(),
            true,
            true,
            Some(DevShellRuntimeOverride::Nix),
            vec!["true".into()],
        );

        assert!(matches!(
            result,
            Err(ApplicationError::RuntimeSelection(
                RuntimeSelectionError::NixNotDeclared
            ))
        ));
        m.assert_nothing_happened();
    }

    #[test]
    fn no_regen_without_override_rejects_unreadable_lazynix_yaml() {
        let m = Mocks::with_unparseable_config();

        let result = run(&m.deps(), false, false, None, vec!["true".into()]);

        assert!(result.is_err());
        assert!(m.nix.develop_command_args().is_none());
        assert!(m.docker_container_runner.executed_command_args().is_none());
    }

    #[test]
    fn rejects_empty_command() {
        let m = Mocks::with_missing_config();

        let result = run(&m.deps(), false, true, None, vec![]);

        assert!(matches!(result, Err(ApplicationError::EmptyRunCommand)));
    }
}
