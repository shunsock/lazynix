use crate::definition::docker::{DevShellRuntimeOverride, DockerContainerConfig};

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
}
