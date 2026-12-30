use std::collections::HashMap;

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer};

use crate::definition::docker::{DevShellRuntimeOverride, DockerContainerConfig};
use crate::definition::env::Env;
use crate::definition::package::Package;
use crate::definition::raw_runtime::RawRuntime;
use crate::definition::runtime::{DeclaredRuntimes, SelectedRuntime};
use crate::definition::task::TaskDef;
use crate::error::{RuntimeDeclarationError, RuntimeSelectionError};
use crate::values::TaskName;

/// Root of the `lazynix.yaml` document.
///
/// `deny_unknown_fields` prevents a misspelled top-level key (e.g.
/// `devshell:` instead of `devShell:`) from silently parsing into an
/// empty document.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DevShellDefinition {
    pub dev_shell: DevShell,
}

/// The `devShell` section: everything needed to render a dev shell flake.
///
/// It is parsed through [`RawDevShell`] so that `runtime` is checked into a
/// [`DeclaredRuntimes`] at parse time. `runtimes` is private on purpose:
/// decide the target with [`DevShell::select_runtime`] so the CLI flag is
/// honored, and say whether an undeclared Docker section matters by choosing
/// [`DevShell::docker_config`] (`None`) or
/// [`DevShell::effective_docker_config`] (defaults).
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "RawDevShell")]
pub struct DevShell {
    pub allow_unfree: bool,

    runtimes: DeclaredRuntimes,

    /// Packages requested for the dev shell.
    pub package: Package,

    pub shell_hook: Vec<String>,

    pub env: Option<Env>,

    pub test: Vec<String>,

    pub task: Option<HashMap<TaskName, TaskDef>>,

    /// Shell alias files to load.
    /// Alias definitions are extracted from the specified files.
    pub shell_alias: Vec<String>,
}

/// `devShell` exactly as written in YAML.
///
/// Every field is spelled out instead of using `#[serde(flatten)]`, which
/// cannot be combined with `deny_unknown_fields`; that attribute keeps a
/// misspelled key (e.g. `shellhook:` for `shellHook:`) from being ignored.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawDevShell {
    #[serde(default = "default_allow_unfree")]
    allow_unfree: bool,

    #[serde(default)]
    runtime: Option<RawRuntime>,

    /// Only detects the 0.8.0 `devShell.docker` section; its content is not
    /// read because it is always an error.
    #[serde(default, deserialize_with = "is_present")]
    docker: bool,

    /// Defaults to empty so a `devShell` built only from `env` / `task` /
    /// `shellHook` does not need an empty `package: {}` placeholder.
    #[serde(default)]
    package: Package,

    #[serde(default)]
    shell_hook: Vec<String>,

    #[serde(default)]
    env: Option<Env>,

    #[serde(default)]
    test: Vec<String>,

    #[serde(default)]
    task: Option<HashMap<TaskName, TaskDef>>,

    #[serde(default)]
    shell_alias: Vec<String>,
}

fn is_present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    IgnoredAny::deserialize(deserializer).map(|_| true)
}

impl TryFrom<RawDevShell> for DevShell {
    type Error = RuntimeDeclarationError;

    fn try_from(raw: RawDevShell) -> Result<Self, Self::Error> {
        if raw.docker {
            return Err(RuntimeDeclarationError::LegacyDockerSection);
        }
        let runtimes = raw
            .runtime
            .ok_or(RuntimeDeclarationError::Missing)?
            .try_into()?;
        Ok(Self {
            allow_unfree: raw.allow_unfree,
            runtimes,
            package: raw.package,
            shell_hook: raw.shell_hook,
            env: raw.env,
            test: raw.test,
            task: raw.task,
            shell_alias: raw.shell_alias,
        })
    }
}

impl DevShell {
    /// Returns the configured [`DockerContainerConfig`], or its defaults
    /// when `docker` is not declared under `runtime` (e.g. flake rendering,
    /// which always defines the Docker image).
    pub fn effective_docker_config(&self) -> DockerContainerConfig {
        self.docker_config().cloned().unwrap_or_default()
    }

    /// Returns the Docker settings only when `docker` is declared under
    /// `runtime`, so checks of Docker settings can be skipped otherwise.
    pub fn docker_config(&self) -> Option<&DockerContainerConfig> {
        match &self.runtimes {
            DeclaredRuntimes::Nix => None,
            DeclaredRuntimes::Docker(docker) | DeclaredRuntimes::Both { docker, .. } => {
                Some(docker)
            }
        }
    }

    /// Chooses the backend from the CLI flag and the declared runtimes.
    /// See [`DeclaredRuntimes::select`].
    pub fn select_runtime(
        &self,
        flag: Option<DevShellRuntimeOverride>,
    ) -> Result<SelectedRuntime, RuntimeSelectionError> {
        self.runtimes.select(flag)
    }
}

fn default_allow_unfree() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::docker::DevShellRuntime;

    #[test]
    fn deserializes_minimal_yaml() {
        let yaml = r#"
devShell:
  runtime:
    nix: {}
  package:
    stable:
      - name: bash
"#;

        let config: DevShellDefinition = serde_yaml::from_str(yaml).unwrap();

        assert!(
            config.dev_shell.allow_unfree,
            "allowUnfree defaults to true"
        );
        assert_eq!(config.dev_shell.runtimes, DeclaredRuntimes::Nix);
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
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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
    fn rejects_misspelled_shell_hook_key_at_parse_time() {
        let yaml = r#"
devShell:
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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

    fn parse(runtime_yaml: &str) -> Result<DevShell, String> {
        let indented: String = runtime_yaml
            .lines()
            .map(|line| format!("  {line}\n"))
            .collect();
        serde_yaml::from_str::<DevShellDefinition>(&format!("devShell:\n{indented}"))
            .map(|definition| definition.dev_shell)
            .map_err(|e| e.to_string())
    }

    fn docker_with_hidden_env() -> DockerContainerConfig {
        DockerContainerConfig {
            hidden_paths: vec![".env".parse().unwrap()],
            ..DockerContainerConfig::default()
        }
    }

    #[test]
    fn declarations_are_read_as_written() {
        let cases = [
            ("runtime:\n  nix: {}", DeclaredRuntimes::Nix),
            ("runtime:\n  nix:", DeclaredRuntimes::Nix),
            ("runtime:\n  default: nix\n  nix: {}", DeclaredRuntimes::Nix),
            (
                "runtime:\n  docker:\n    hiddenPaths: [.env]",
                DeclaredRuntimes::Docker(docker_with_hidden_env()),
            ),
            (
                "runtime:\n  docker:",
                DeclaredRuntimes::Docker(DockerContainerConfig::default()),
            ),
            (
                "runtime:\n  default: docker\n  nix: {}\n  docker: {}",
                DeclaredRuntimes::Both {
                    default: DevShellRuntime::Docker,
                    docker: DockerContainerConfig::default(),
                },
            ),
            (
                "runtime:\n  default: nix\n  nix: {}\n  docker: {}",
                DeclaredRuntimes::Both {
                    default: DevShellRuntime::Nix,
                    docker: DockerContainerConfig::default(),
                },
            ),
        ];

        for (yaml, expected) in cases {
            let shell = parse(yaml).unwrap_or_else(|e| panic!("{yaml:?} should parse: {e}"));
            assert_eq!(shell.runtimes, expected, "{yaml:?}");
        }
    }

    #[test]
    fn invalid_declarations_are_rejected_for_the_expected_reason() {
        let cases = [
            ("runtime:\n  nix: {}\n  docker: {}", "`default`"),
            ("runtime:\n  default: docker\n  nix: {}", "`default`"),
            ("runtime:\n  default: nix\n  docker: {}", "`default`"),
            ("runtime:\n  default: nix", "declare"),
            ("{}", "`runtime` is missing"),
            ("runtime:", "`runtime` is missing"),
            ("runtime: {}", "declare"),
            ("runtime:\n  nxi: {}", "unknown field `nxi`"),
            (
                "runtime:\n  docker:\n    hidenPaths: [.env]",
                "unknown field `hidenPaths`",
            ),
        ];

        for (yaml, reason) in cases {
            let message = parse(yaml).expect_err(yaml);
            assert!(message.contains(reason), "{yaml:?} failed with: {message}");
        }
    }

    #[test]
    fn version_0_8_0_syntax_points_to_the_new_syntax() {
        let cases = [
            ("runtime: docker", "`docker:`"),
            ("runtime: nix", "`nix: {}`"),
            (
                "runtime:\n  nix: {}\ndocker:\n  os: linux",
                "move `docker:` under `runtime:`",
            ),
            ("docker:\n  os: linux", "move `docker:` under `runtime:`"),
        ];

        for (yaml, hint) in cases {
            let message = parse(yaml).expect_err(yaml);
            assert!(message.contains(hint), "{yaml:?} failed with: {message}");
        }
    }

    #[test]
    fn docker_config_exists_only_when_docker_is_declared() {
        let nix = parse("runtime:\n  nix: {}").unwrap();
        let docker = parse("runtime:\n  docker:\n    hiddenPaths: [.env]").unwrap();

        assert_eq!(nix.docker_config(), None);
        assert_eq!(docker.docker_config(), Some(&docker_with_hidden_env()));
    }

    #[test]
    fn effective_docker_config_falls_back_to_defaults_when_docker_is_undeclared() {
        let nix = parse("runtime:\n  nix: {}").unwrap();

        assert_eq!(
            nix.effective_docker_config(),
            DockerContainerConfig::default()
        );
    }

    #[test]
    fn select_runtime_uses_the_declared_docker_settings() {
        let shell = parse("runtime:\n  docker:\n    hiddenPaths: [.env]").unwrap();

        assert_eq!(
            shell.select_runtime(None),
            Ok(SelectedRuntime::Docker(docker_with_hidden_env()))
        );
        assert_eq!(
            shell.select_runtime(Some(DevShellRuntimeOverride::Nix)),
            Err(RuntimeSelectionError::NixNotDeclared)
        );
    }
}
