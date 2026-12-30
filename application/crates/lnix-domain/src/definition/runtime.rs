use crate::definition::docker::{DevShellRuntime, DevShellRuntimeOverride, DockerContainerConfig};
use crate::error::RuntimeSelectionError;

/// The runtimes `devShell.runtime` allows commands to run in.
///
/// The Docker settings live inside the variants that declare Docker, so a
/// configuration that isolates but can still run on the host cannot be
/// built by accident. `default` exists only when both are declared,
/// because a single declaration leaves nothing to choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredRuntimes {
    Nix,
    Docker(DockerContainerConfig),
    Both {
        default: DevShellRuntime,
        docker: DockerContainerConfig,
    },
}

impl DeclaredRuntimes {
    /// Chooses the backend: the CLI flag if given, otherwise the declared
    /// default. Fails when the flag names a runtime that was not declared.
    ///
    /// The returned `SelectedRuntime` owns a copy of the Docker settings
    /// so it does not keep the config borrowed.
    pub fn select(
        &self,
        flag: Option<DevShellRuntimeOverride>,
    ) -> Result<SelectedRuntime, RuntimeSelectionError> {
        match (self, flag) {
            (Self::Nix, None | Some(DevShellRuntimeOverride::Nix)) => Ok(SelectedRuntime::Nix),
            (Self::Nix, Some(DevShellRuntimeOverride::Docker)) => {
                Err(RuntimeSelectionError::DockerNotDeclared)
            }
            (Self::Docker(docker), None | Some(DevShellRuntimeOverride::Docker)) => {
                Ok(SelectedRuntime::Docker(docker.clone()))
            }
            (Self::Docker(_), Some(DevShellRuntimeOverride::Nix)) => {
                Err(RuntimeSelectionError::NixNotDeclared)
            }
            (Self::Both { default, docker }, flag) => {
                // Resolve the effective choice first: both are declared, so
                // the flag only decides between them and never fails.
                let want = flag.map_or(*default, |flag| match flag {
                    DevShellRuntimeOverride::Nix => DevShellRuntime::Nix,
                    DevShellRuntimeOverride::Docker => DevShellRuntime::Docker,
                });
                Ok(match want {
                    DevShellRuntime::Nix => SelectedRuntime::Nix,
                    DevShellRuntime::Docker => SelectedRuntime::Docker(docker.clone()),
                })
            }
        }
    }
}

/// The execution backend chosen for one command invocation, carrying the
/// Docker settings it needs so callers never re-read them from the config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectedRuntime {
    Nix,
    Docker(DockerContainerConfig),
}

impl SelectedRuntime {
    /// Selects the backend when no `lazynix.yaml` is available
    /// (`run --no-regen` with a deleted or irrelevant file): only the CLI
    /// flag can choose Docker, and it runs with default settings.
    pub fn without_config(flag: Option<DevShellRuntimeOverride>) -> Self {
        match flag {
            Some(DevShellRuntimeOverride::Docker) => Self::Docker(DockerContainerConfig::default()),
            Some(DevShellRuntimeOverride::Nix) | None => Self::Nix,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_flag_selects_nix() {
        assert_eq!(SelectedRuntime::without_config(None), SelectedRuntime::Nix);
    }

    #[test]
    fn nix_flag_selects_nix() {
        assert_eq!(
            SelectedRuntime::without_config(Some(DevShellRuntimeOverride::Nix)),
            SelectedRuntime::Nix
        );
    }

    #[test]
    fn docker_flag_selects_docker_with_default_settings() {
        assert_eq!(
            SelectedRuntime::without_config(Some(DevShellRuntimeOverride::Docker)),
            SelectedRuntime::Docker(DockerContainerConfig::default())
        );
    }

    fn docker_config() -> DockerContainerConfig {
        DockerContainerConfig {
            network: "none".parse().unwrap(),
            ..DockerContainerConfig::default()
        }
    }

    fn both(default: DevShellRuntime) -> DeclaredRuntimes {
        DeclaredRuntimes::Both {
            default,
            docker: docker_config(),
        }
    }

    #[test]
    fn selection_follows_declarations_and_flag() {
        use DevShellRuntimeOverride::{Docker as DockerFlag, Nix as NixFlag};
        let nix = SelectedRuntime::Nix;
        let docker = SelectedRuntime::Docker(docker_config());
        let nix_missing = Err(RuntimeSelectionError::NixNotDeclared);
        let docker_missing = Err(RuntimeSelectionError::DockerNotDeclared);

        // (declaration, no flag, --nix, --docker)
        let table = [
            (
                DeclaredRuntimes::Nix,
                Ok(nix.clone()),
                Ok(nix.clone()),
                docker_missing,
            ),
            (
                DeclaredRuntimes::Docker(docker_config()),
                Ok(docker.clone()),
                nix_missing,
                Ok(docker.clone()),
            ),
            (
                both(DevShellRuntime::Nix),
                Ok(nix.clone()),
                Ok(nix.clone()),
                Ok(docker.clone()),
            ),
            (
                both(DevShellRuntime::Docker),
                Ok(docker.clone()),
                Ok(nix),
                Ok(docker),
            ),
        ];

        for (declared, by_default, with_nix, with_docker) in table {
            assert_eq!(
                declared.select(None),
                by_default,
                "{declared:?} without flag"
            );
            assert_eq!(
                declared.select(Some(NixFlag)),
                with_nix,
                "{declared:?} --nix"
            );
            assert_eq!(
                declared.select(Some(DockerFlag)),
                with_docker,
                "{declared:?} --docker"
            );
        }
    }

    #[test]
    fn undeclared_runtime_error_names_the_runtime_and_the_runtime_section() {
        let nix = DeclaredRuntimes::Docker(docker_config())
            .select(Some(DevShellRuntimeOverride::Nix))
            .unwrap_err()
            .to_string();
        let docker = DeclaredRuntimes::Nix
            .select(Some(DevShellRuntimeOverride::Docker))
            .unwrap_err()
            .to_string();

        assert!(
            nix.contains("`nix`") && nix.contains("`runtime`"),
            "got: {nix}"
        );
        assert!(
            docker.contains("`docker`") && docker.contains("`runtime`"),
            "got: {docker}"
        );
    }
}
