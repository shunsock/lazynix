use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::definition::docker::{DevShellRuntime, DevShellRuntimeOverride, DockerContainerConfig};
use crate::definition::env::Env;
use crate::definition::package::Package;
use crate::definition::runtime::SelectedRuntime;
use crate::definition::task::TaskDef;
use crate::values::TaskName;

/// Root of the `lazynix.yaml` document.
///
/// `deny_unknown_fields` prevents a misspelled top-level key (e.g.
/// `devshell:` instead of `devShell:`) from silently parsing into an
/// empty document.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DevShellDefinition {
    pub dev_shell: DevShell,
}

/// The `devShell` section: everything needed to render a dev shell flake.
///
/// `deny_unknown_fields` prevents a misspelled key (e.g. `shellhook:`
/// instead of `shellHook:`) from silently being ignored.
///
/// `runtime` and `docker` are private on purpose. Reading `runtime`
/// directly misses the CLI flag override, so decide the target with
/// [`DevShell::select_runtime`]. For `docker`, callers must say whether
/// an undeclared section matters: [`DevShell::docker_config`] returns
/// `None`, [`DevShell::effective_docker_config`] fills in the defaults.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DevShell {
    #[serde(default = "default_allow_unfree")]
    pub allow_unfree: bool,

    #[serde(default)]
    runtime: DevShellRuntime,

    #[serde(default)]
    docker: Option<DockerContainerConfig>,

    /// Packages requested for the dev shell. Defaults to empty so a
    /// `devShell` built only from `env` / `task` / `shellHook` does not
    /// need an empty `package: {}` placeholder.
    #[serde(default)]
    pub package: Package,

    #[serde(default)]
    pub shell_hook: Vec<String>,

    #[serde(default)]
    pub env: Option<Env>,

    #[serde(default)]
    pub test: Vec<String>,

    #[serde(default)]
    pub task: Option<HashMap<TaskName, TaskDef>>,

    /// Shell alias files to load.
    /// Alias definitions are extracted from the specified files.
    #[serde(default)]
    pub shell_alias: Vec<String>,
}

impl DevShell {
    /// Returns the configured [`DockerContainerConfig`], or its defaults
    /// when `devShell.docker` is omitted (e.g. `lnix develop --docker`
    /// on a minimal `lazynix.yaml`).
    pub fn effective_docker_config(&self) -> DockerContainerConfig {
        self.docker.clone().unwrap_or_default()
    }

    /// Returns the `devShell.docker` section only when it was declared,
    /// so checks of Docker settings can be skipped for undeclared ones.
    pub fn docker_config(&self) -> Option<&DockerContainerConfig> {
        self.docker.as_ref()
    }

    /// Chooses the backend with precedence: CLI flag, then
    /// `devShell.runtime`, then the default (`Nix`). Docker settings
    /// fall back to their defaults when `devShell.docker` is omitted.
    pub fn select_runtime(&self, flag: Option<DevShellRuntimeOverride>) -> SelectedRuntime {
        let runtime = match flag {
            Some(DevShellRuntimeOverride::Docker) => DevShellRuntime::Docker,
            Some(DevShellRuntimeOverride::Nix) => DevShellRuntime::Nix,
            None => self.runtime,
        };
        match runtime {
            DevShellRuntime::Nix => SelectedRuntime::Nix,
            DevShellRuntime::Docker => SelectedRuntime::Docker(self.effective_docker_config()),
        }
    }
}

fn default_allow_unfree() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_minimal_yaml() {
        let yaml = r#"
devShell:
  package:
    stable:
      - name: bash
"#;

        let config: DevShellDefinition = serde_yaml::from_str(yaml).unwrap();

        assert!(
            config.dev_shell.allow_unfree,
            "allowUnfree defaults to true"
        );
        assert_eq!(config.dev_shell.runtime, DevShellRuntime::Nix);
        assert!(config.dev_shell.docker.is_none());
        assert_eq!(config.dev_shell.package.stable.len(), 1);
        assert!(config.dev_shell.env.is_none());
        assert!(config.dev_shell.task.is_none());
        assert!(config.dev_shell.test.is_empty());
        assert!(config.dev_shell.shell_alias.is_empty());
    }

    #[test]
    fn package_section_is_optional_when_only_shell_hook_is_set() {
        let yaml = r#"
devShell:
  shellHook:
    - echo hi
"#;

        let config: DevShellDefinition = serde_yaml::from_str(yaml).unwrap();

        assert!(config.dev_shell.package.stable.is_empty());
        assert!(config.dev_shell.package.unstable.is_empty());
        assert!(config.dev_shell.package.pinned.is_empty());
        assert_eq!(config.dev_shell.shell_hook, vec!["echo hi".to_string()]);
    }

    #[test]
    fn deserializes_task_section_with_validated_names() {
        let yaml = r#"
devShell:
  package:
    stable:
      - name: bash
  task:
    my-task_123:
      description: "Valid task"
      commands:
        - echo "test"
"#;

        let config: DevShellDefinition = serde_yaml::from_str(yaml).unwrap();

        let tasks = config.dev_shell.task.unwrap();
        let task = tasks.get(&"my-task_123".parse().unwrap()).unwrap();
        assert_eq!(task.description.as_deref(), Some("Valid task"));
        assert_eq!(task.commands, vec!["echo \"test\""]);
    }

    #[test]
    fn rejects_invalid_task_name_at_parse_time() {
        let yaml = r#"
devShell:
  package:
    stable:
      - name: bash
  task:
    invalid@task:
      commands:
        - echo "test"
"#;

        let result = serde_yaml::from_str::<DevShellDefinition>(yaml);

        let message = result.unwrap_err().to_string();
        assert!(message.contains("Invalid task name"), "got: {message}");
    }

    #[test]
    fn deserializes_docker_runtime_and_container_config() {
        let yaml = r#"
devShell:
  runtime: docker
  docker:
    os: linux
    arch: arm64
    workdir: /workspace
    network: none
    ports:
      - "8080:8080"
  package:
    stable:
      - name: bash
"#;

        let config: DevShellDefinition = serde_yaml::from_str(yaml).unwrap();

        assert_eq!(config.dev_shell.runtime, DevShellRuntime::Docker);
        let docker = config.dev_shell.effective_docker_config();
        assert_eq!(
            docker.explicit_nix_target_system().as_deref(),
            Some("aarch64-linux")
        );
        assert_eq!(docker.network.as_str(), "none");
        assert_eq!(docker.ports[0].as_str(), "8080:8080");
    }

    #[test]
    fn rejects_misspelled_shell_hook_key_at_parse_time() {
        let yaml = r#"
devShell:
  package:
    stable:
      - name: bash
  shellhook:
    - echo hi
"#;

        let result = serde_yaml::from_str::<DevShellDefinition>(yaml);

        let message = result.unwrap_err().to_string();
        assert!(
            message.contains("unknown field") && message.contains("shellhook"),
            "got: {message}"
        );
    }

    #[test]
    fn rejects_misspelled_top_level_key_at_parse_time() {
        let yaml = r#"
devshell:
  package:
    stable:
      - name: bash
"#;

        let result = serde_yaml::from_str::<DevShellDefinition>(yaml);

        let message = result.unwrap_err().to_string();
        assert!(
            message.contains("unknown field") && message.contains("devshell"),
            "got: {message}"
        );
    }

    fn dev_shell_from(yaml: &str) -> DevShell {
        serde_yaml::from_str::<DevShellDefinition>(yaml)
            .unwrap()
            .dev_shell
    }

    #[test]
    fn select_runtime_prefers_cli_flag_over_yaml_runtime() {
        let nix = dev_shell_from("devShell:\n  runtime: nix\n");
        let docker = dev_shell_from("devShell:\n  runtime: docker\n");

        assert_eq!(
            nix.select_runtime(Some(DevShellRuntimeOverride::Docker)),
            SelectedRuntime::Docker(DockerContainerConfig::default())
        );
        assert_eq!(
            docker.select_runtime(Some(DevShellRuntimeOverride::Nix)),
            SelectedRuntime::Nix
        );
        assert_eq!(
            docker.select_runtime(None),
            SelectedRuntime::Docker(DockerContainerConfig::default())
        );
        assert_eq!(nix.select_runtime(None), SelectedRuntime::Nix);
    }

    #[test]
    fn select_runtime_carries_declared_docker_settings() {
        let shell = dev_shell_from("devShell:\n  runtime: docker\n  docker:\n    network: none\n");

        let SelectedRuntime::Docker(config) = shell.select_runtime(None) else {
            panic!("expected Docker");
        };

        assert_eq!(config.network.as_str(), "none");
    }

    #[test]
    fn select_runtime_uses_default_settings_when_docker_is_undeclared() {
        let shell = dev_shell_from("devShell:\n  runtime: docker\n");

        assert_eq!(
            shell.select_runtime(None),
            SelectedRuntime::Docker(DockerContainerConfig::default())
        );
    }
}
