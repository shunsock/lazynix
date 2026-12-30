//! `lnix task` — run a named task defined in `lazynix.yaml`, or list
//! the available tasks when no name is given.

use std::collections::HashMap;

use lnix_domain::{
    DevShellRuntimeOverride, SelectedRuntime, TaskDef, TaskName, cli_args_would_be_dropped,
    interpolate_command, list_tasks, validate_config,
};

use crate::deps::Deps;
use crate::error::ApplicationError;
use crate::event::UseCaseEvent;
use crate::runtime::{
    emit_docker_runtime_diagnostics, prepare_docker_image_with_events,
    resolve_docker_runtime_options_with_events,
};

/// Runs the task named by `task_name`, or — when `task_name` is
/// `None` — lists the tasks declared in `lazynix.yaml` and returns.
///
/// Unlike the flake-generating commands, tasks read the config as-is:
/// no pinned resolution, no dotenv check, no flake regeneration.
pub fn task(
    d: &Deps,
    task_name: Option<&str>,
    args: &[String],
    runtime_override: Option<DevShellRuntimeOverride>,
) -> Result<i32, ApplicationError> {
    match task_name {
        Some(name) => run_named_task(d, name, args, runtime_override),
        None => list_available_tasks(d),
    }
}

/// Reads the config, reports the sorted list of declared tasks via
/// [`UseCaseEvent::TaskList`], and exits successfully without
/// touching Nix — discovery should never require a working flake.
fn list_available_tasks(d: &Deps) -> Result<i32, ApplicationError> {
    d.reporter.report(&UseCaseEvent::ReadingConfig);
    let config = d.repo.read_config()?;

    d.reporter.report(&UseCaseEvent::ValidatingConfig);
    for diagnostic in validate_config(&config).map_err(lnix_domain::ConfigError::from)? {
        d.reporter
            .report(&UseCaseEvent::ConfigDiagnostic(diagnostic.to_string()));
    }

    let summaries = config
        .dev_shell
        .task
        .as_ref()
        .map(list_tasks)
        .unwrap_or_default();
    d.reporter.report(&UseCaseEvent::TaskList(summaries));
    Ok(0)
}

fn run_named_task(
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

    let selected_runtime = config.dev_shell.select_runtime(runtime_override)?;

    let tasks = config
        .dev_shell
        .task
        .as_ref()
        .ok_or(ApplicationError::NoTasksDefined)?;
    let task_def = tasks
        .get(&task_name)
        .ok_or_else(|| ApplicationError::TaskNotFound {
            name: task_name.to_string(),
            available: available_tasks_summary(tasks),
        })?;

    if cli_args_would_be_dropped(&task_def.commands, args) {
        d.reporter.report(&UseCaseEvent::ConfigDiagnostic(format!(
            "task '{task_name}' has no {{{{.CLI_ARGS}}}} placeholder; the arguments you passed will be ignored"
        )));
    }

    let commands = interpolate_command(&task_def.commands, args);
    let task_description = task_def.description.clone();

    match selected_runtime {
        SelectedRuntime::Nix => {
            d.reporter.report(&UseCaseEvent::RunningTask {
                name: task_name,
                description: task_description,
            });
            Ok(d.nix.run_task(&commands)?)
        }
        SelectedRuntime::Docker(docker_config) => {
            emit_docker_runtime_diagnostics(d, &config);
            let resolved_options = resolve_docker_runtime_options_with_events(d, &docker_config)?;
            let image = prepare_docker_image_with_events(d)?;
            d.reporter.report(&UseCaseEvent::RunningTask {
                name: task_name,
                description: task_description,
            });
            Ok(d.docker_container_runner.execute_sequential_task(
                &image,
                &docker_config,
                &resolved_options,
                &commands,
            )?)
        }
    }
}

/// Renders `tasks`' names as a comma-separated list for the "not
/// found" error, sorted so the message is deterministic.
fn available_tasks_summary(tasks: &HashMap<TaskName, TaskDef>) -> String {
    let names: Vec<String> = list_tasks(tasks)
        .into_iter()
        .map(|summary| summary.name.to_string())
        .collect();
    if names.is_empty() {
        "(none defined)".to_string()
    } else {
        names.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mocks::*;
    use lnix_domain::RuntimeSelectionError;

    const TASK_CONFIG: &str = "devShell:\n  runtime:\n    default: nix\n    nix: {}\n    docker: {}\n  package:\n    stable:\n      - name: bash\n  task:\n    greet:\n      description: Say hi\n      commands:\n        - echo hi {{.CLI_ARGS}}\n";

    #[test]
    fn interpolates_args_and_runs_the_task_in_nix_by_default() {
        let m = Mocks::with_config(config_from_yaml(TASK_CONFIG));

        let code = task(&m.deps(), Some("greet"), &["world".to_string()], None).unwrap();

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
            Some("greet"),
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
    fn nix_override_on_docker_only_config_fails_before_any_side_effect() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable: []\n    pinned:\n      - name: go\n        version: \"1.21.13\"\n  test:\n    - cargo test\n  task:\n    greet:\n      commands:\n        - echo hi\n",
        ));

        let result = task(
            &m.deps(),
            Some("greet"),
            &[],
            Some(DevShellRuntimeOverride::Nix),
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
    fn runtime_selection_error_precedes_task_lookup_errors() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable: []\n",
        ));

        let without_tasks = task(
            &m.deps(),
            Some("greet"),
            &[],
            Some(DevShellRuntimeOverride::Nix),
        );

        assert!(matches!(
            without_tasks,
            Err(ApplicationError::RuntimeSelection(
                RuntimeSelectionError::NixNotDeclared
            ))
        ));

        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable: []\n    pinned:\n      - name: go\n        version: \"1.21.13\"\n  test:\n    - cargo test\n  task:\n    greet:\n      commands:\n        - echo hi\n",
        ));

        let unknown_task = task(
            &m.deps(),
            Some("nonexistent"),
            &[],
            Some(DevShellRuntimeOverride::Nix),
        );

        assert!(matches!(
            unknown_task,
            Err(ApplicationError::RuntimeSelection(
                RuntimeSelectionError::NixNotDeclared
            ))
        ));
    }

    #[test]
    fn warns_when_args_are_passed_to_a_task_without_the_placeholder() {
        let config = "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n  task:\n    build:\n      commands:\n        - cargo build\n";
        let m = Mocks::with_config(config_from_yaml(config));

        let code = task(&m.deps(), Some("build"), &["--release".to_string()], None).unwrap();

        assert_eq!(code, 0);
        assert!(m.reporter.events().iter().any(|e| matches!(
            e,
            UseCaseEvent::ConfigDiagnostic(msg)
                if msg.contains("build") && msg.contains("{{.CLI_ARGS}}")
        )));
    }

    #[test]
    fn does_not_warn_when_the_task_has_the_placeholder() {
        let m = Mocks::with_config(config_from_yaml(TASK_CONFIG));

        task(&m.deps(), Some("greet"), &["world".to_string()], None).unwrap();

        assert!(
            !m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::ConfigDiagnostic(_)))
        );
    }

    #[test]
    fn does_not_warn_when_no_args_are_passed() {
        let config = "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n  task:\n    build:\n      commands:\n        - cargo build\n";
        let m = Mocks::with_config(config_from_yaml(config));

        task(&m.deps(), Some("build"), &[], None).unwrap();

        assert!(
            !m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::ConfigDiagnostic(_)))
        );
    }

    #[test]
    fn errors_when_no_tasks_are_defined() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        ));

        let result = task(&m.deps(), Some("greet"), &[], None);

        assert!(matches!(result, Err(ApplicationError::NoTasksDefined)));
    }

    #[test]
    fn errors_when_the_task_is_not_found_and_lists_available_tasks() {
        let m = Mocks::with_config(config_from_yaml(TASK_CONFIG));

        let result = task(&m.deps(), Some("nonexistent"), &[], None);

        assert!(matches!(
            &result,
            Err(ApplicationError::TaskNotFound { name, available })
                if name == "nonexistent" && available == "greet"
        ));
    }

    #[test]
    fn rejects_invalid_task_name_before_reading_config() {
        let m = Mocks::with_missing_config();

        let result = task(&m.deps(), Some("bad@name"), &[], None);

        assert!(matches!(result, Err(ApplicationError::InvalidInput(_))));
    }

    #[test]
    fn lists_tasks_sorted_by_name_without_touching_nix() {
        let config = "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n  task:\n    zeta:\n      commands:\n        - echo z\n    alpha:\n      description: First task\n      commands:\n        - echo a\n";
        let m = Mocks::with_config(config_from_yaml(config));

        let code = task(&m.deps(), None, &[], None).unwrap();

        assert_eq!(code, 0);
        assert!(m.nix.run_task_commands().is_none());
        assert!(m.docker_container_runner.executed_task_commands().is_none());
        let events = m.reporter.events();
        let listed = events.iter().find_map(|e| match e {
            UseCaseEvent::TaskList(tasks) => Some(tasks.clone()),
            _ => None,
        });
        let names: Vec<String> = listed
            .expect("TaskList event should be reported")
            .iter()
            .map(|t| t.name.to_string())
            .collect();
        assert_eq!(names, vec!["alpha".to_string(), "zeta".to_string()]);
    }

    #[test]
    fn lists_empty_when_no_tasks_are_defined() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        ));

        let code = task(&m.deps(), None, &[], None).unwrap();

        assert_eq!(code, 0);
        let events = m.reporter.events();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, UseCaseEvent::TaskList(tasks) if tasks.is_empty()))
        );
    }
}
