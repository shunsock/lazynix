//! `lnix task` — run a named task defined in `lazynix.yaml`.

use lnix_domain::{
    DevShellRuntime, DevShellRuntimeOverride, TaskName, interpolate_command,
    resolve_effective_dev_shell_runtime, validate_config,
};

use crate::deps::Deps;
use crate::error::ApplicationError;
use crate::event::UseCaseEvent;
use crate::runtime::{emit_docker_runtime_diagnostics, prepare_docker_image_with_events};

/// Looks up `task_name`, interpolates `args` into its commands, and
/// runs them sequentially in `nix develop` or an isolated Docker
/// container. Returns the task's exit code.
///
/// Unlike the flake-generating commands, tasks read the config as-is:
/// no pinned resolution, no dotenv check, no flake regeneration.
pub fn task(
    d: &Deps,
    task_name: &str,
    args: &[String],
    runtime_override: Option<DevShellRuntimeOverride>,
) -> Result<i32, ApplicationError> {
    let task_name: TaskName = task_name.parse()?;

    d.reporter.report(&UseCaseEvent::ReadingConfig);
    let config = d.repo.read_config()?;

    d.reporter.report(&UseCaseEvent::ValidatingConfig);
    for diagnostic in validate_config(&config).map_err(lnix_domain::ConfigError::from)? {
        d.reporter
            .report(&UseCaseEvent::ConfigDiagnostic(diagnostic.to_string()));
    }

    let configured_runtime = config.dev_shell.runtime;
    let docker_config = config.dev_shell.effective_docker_config();
    let effective_runtime =
        resolve_effective_dev_shell_runtime(runtime_override, configured_runtime);

    let tasks = config
        .dev_shell
        .task
        .as_ref()
        .ok_or(ApplicationError::NoTasksDefined)?;
    let task_def = tasks
        .get(&task_name)
        .ok_or_else(|| ApplicationError::TaskNotFound(task_name.to_string()))?;

    let commands = interpolate_command(&task_def.commands, args);
    let task_description = task_def.description.clone();

    match effective_runtime {
        DevShellRuntime::Nix => {
            d.reporter.report(&UseCaseEvent::RunningTask {
                name: task_name,
                description: task_description,
            });
            Ok(d.nix.run_task(&commands)?)
        }
        DevShellRuntime::Docker => {
            emit_docker_runtime_diagnostics(d, &config);
            let image = prepare_docker_image_with_events(d)?;
            d.reporter.report(&UseCaseEvent::RunningTask {
                name: task_name,
                description: task_description,
            });
            Ok(d.docker_container_runner.execute_sequential_task(
                &image,
                &docker_config,
                &commands,
            )?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mocks::*;

    const TASK_CONFIG: &str = "devShell:\n  package:\n    stable:\n      - name: bash\n  task:\n    greet:\n      description: Say hi\n      commands:\n        - echo hi {{.CLI_ARGS}}\n";

    #[test]
    fn interpolates_args_and_runs_the_task_in_nix_by_default() {
        let m = Mocks::with_config(config_from_yaml(TASK_CONFIG));

        let code = task(&m.deps(), "greet", &["world".to_string()], None).unwrap();

        assert_eq!(code, 0);
        assert_eq!(
            m.nix.run_task_commands().unwrap(),
            vec!["echo hi 'world'".to_string()]
        );
        assert!(m.docker_container_runner.executed_task_commands().is_none());
        assert!(m.reporter.events().iter().any(|e| matches!(
            e,
            UseCaseEvent::RunningTask { name, .. } if name.as_str() == "greet"
        )));
    }

    #[test]
    fn runs_task_in_docker_and_propagates_exit_code() {
        let m = Mocks::with_config(config_from_yaml(TASK_CONFIG)).with_docker_exit_code(7);

        let code = task(
            &m.deps(),
            "greet",
            &["docker".to_string()],
            Some(DevShellRuntimeOverride::Docker),
        )
        .unwrap();

        assert_eq!(code, 7);
        assert!(m.nix.run_task_commands().is_none());
        assert_eq!(
            m.docker_container_runner.executed_task_commands().unwrap(),
            vec!["echo hi 'docker'".to_string()]
        );
    }

    #[test]
    fn errors_when_no_tasks_are_defined() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  package:\n    stable:\n      - name: bash\n",
        ));

        let result = task(&m.deps(), "greet", &[], None);

        assert!(matches!(result, Err(ApplicationError::NoTasksDefined)));
    }

    #[test]
    fn errors_when_the_task_is_not_found() {
        let m = Mocks::with_config(config_from_yaml(TASK_CONFIG));

        let result = task(&m.deps(), "nonexistent", &[], None);

        assert!(
            matches!(result, Err(ApplicationError::TaskNotFound(name)) if name == "nonexistent")
        );
    }

    #[test]
    fn rejects_invalid_task_name_before_reading_config() {
        let m = Mocks::with_missing_config();

        let result = task(&m.deps(), "bad@name", &[], None);

        assert!(matches!(result, Err(ApplicationError::InvalidInput(_))));
    }
}
