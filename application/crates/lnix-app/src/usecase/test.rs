//! `lnix test` — generate the flake and run declared test commands.

use lnix_domain::{DevShellRuntimeOverride, SelectedRuntime};

use crate::deps::Deps;
use crate::error::ApplicationError;
use crate::event::UseCaseEvent;
use crate::pipeline;
use crate::runtime::{
    emit_docker_runtime_diagnostics, prepare_docker_image_with_events,
    resolve_docker_runtime_options_with_events,
};

/// Renders `flake.nix` and runs the test commands in `nix develop` or
/// an isolated Docker container.
///
/// Fails fast (before writing the flake) when no tests are declared.
pub fn test(
    d: &Deps,
    update_lock: bool,
    runtime_override: Option<DevShellRuntimeOverride>,
) -> Result<i32, ApplicationError> {
    let (loaded, selected_runtime) = pipeline::load_config_with_runtime(d, runtime_override)?;

    if loaded.config.dev_shell.test.is_empty() {
        return Err(ApplicationError::NoTestCommands);
    }

    pipeline::write_flake(d, &loaded)?;
    pipeline::maybe_update_lock(d, update_lock)?;

    match selected_runtime {
        SelectedRuntime::Nix => {
            d.reporter.report(&UseCaseEvent::EnteringTestRun);
            Ok(d.nix.test()?)
        }
        SelectedRuntime::Docker(docker_config) => {
            emit_docker_runtime_diagnostics(d, &loaded.config);
            let resolved_options = resolve_docker_runtime_options_with_events(d, &docker_config)?;
            let image = prepare_docker_image_with_events(d)?;
            d.reporter.report(&UseCaseEvent::EnteringTestRun);
            Ok(d.docker_container_runner.execute_test_suite(
                &image,
                &docker_config,
                &resolved_options,
            )?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mocks::*;
    use lnix_domain::RuntimeSelectionError;

    #[test]
    fn runs_declared_tests_after_writing_flake() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n  test:\n    - cargo test\n",
        ));

        let code = test(&m.deps(), false, None).unwrap();

        assert_eq!(code, 0);
        assert!(m.flake_writer.written().is_some());
        assert_eq!(m.nix.test_calls(), 1);
        assert_eq!(m.docker_container_runner.test_suite_calls(), 0);
        assert!(
            m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::EnteringTestRun))
        );
    }

    #[test]
    fn runs_tests_in_docker_and_propagates_non_zero_exit_code() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    default: nix\n    nix: {}\n    docker: {}\n  package:\n    stable:\n      - name: bash\n  test:\n    - cargo test\n",
        ))
        .with_docker_exit_code(5);

        let code = test(&m.deps(), false, Some(DevShellRuntimeOverride::Docker)).unwrap();

        assert_eq!(code, 5);
        assert_eq!(m.nix.test_calls(), 0);
        assert_eq!(m.docker_container_runner.prepare_calls(), 1);
        assert_eq!(m.docker_container_runner.test_suite_calls(), 1);
    }

    #[test]
    fn nix_override_on_docker_only_config_fails_before_any_side_effect() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable: []\n    pinned:\n      - name: go\n        version: \"1.21.13\"\n  test:\n    - cargo test\n  task:\n    greet:\n      commands:\n        - echo hi\n",
        ));

        let result = test(&m.deps(), true, Some(DevShellRuntimeOverride::Nix));

        assert!(matches!(
            result,
            Err(ApplicationError::RuntimeSelection(
                RuntimeSelectionError::NixNotDeclared
            ))
        ));
        m.assert_nothing_happened();
    }

    #[test]
    fn runtime_selection_error_precedes_missing_tests_error() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    docker: {}\n  package:\n    stable: []\n",
        ));

        let result = test(&m.deps(), false, Some(DevShellRuntimeOverride::Nix));

        assert!(matches!(
            result,
            Err(ApplicationError::RuntimeSelection(
                RuntimeSelectionError::NixNotDeclared
            ))
        ));
    }

    #[test]
    fn fails_fast_when_no_tests_declared() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        ));

        let result = test(&m.deps(), false, None);

        assert!(matches!(result, Err(ApplicationError::NoTestCommands)));
        assert!(m.flake_writer.written().is_none());
        assert_eq!(m.nix.test_calls(), 0);
    }
}
