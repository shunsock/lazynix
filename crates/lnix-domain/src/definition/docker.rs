use serde::{Deserialize, Serialize};

use crate::values::{
    DockerNetworkMode, DockerPortMapping, DockerTargetArch, DockerTargetOs, DockerWorkdirPath,
};

/// Execution backend selected for the dev shell (`devShell.runtime`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DevShellRuntime {
    #[default]
    Nix,
    Docker,
}

/// Explicit CLI override (`--docker` or `--nix`) taking precedence over
/// `devShell.runtime` in `lazynix.yaml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevShellRuntimeOverride {
    Nix,
    Docker,
}

/// Resolves the effective [`DevShellRuntime`] with precedence:
/// CLI flag > `lazynix.yaml` (`devShell.runtime`) > default (`Nix`).
pub fn resolve_effective_dev_shell_runtime(
    cli_override: Option<DevShellRuntimeOverride>,
    configured_runtime: DevShellRuntime,
) -> DevShellRuntime {
    match cli_override {
        Some(DevShellRuntimeOverride::Docker) => DevShellRuntime::Docker,
        Some(DevShellRuntimeOverride::Nix) => DevShellRuntime::Nix,
        None => configured_runtime,
    }
}

/// Optional `devShell.docker` section configuring OCI image generation
/// and container isolation parameters.
///
/// `deny_unknown_fields` prevents typos (e.g. `net: none` or
/// `workingDir: /app`) from silently falling back to permissive defaults
/// like `network: bridge`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerContainerConfig {
    #[serde(default)]
    pub os: DockerTargetOs,

    #[serde(default)]
    pub arch: Option<DockerTargetArch>,

    #[serde(default)]
    pub workdir: DockerWorkdirPath,

    #[serde(default)]
    pub network: DockerNetworkMode,

    #[serde(default)]
    pub ports: Vec<DockerPortMapping>,
}

impl DockerContainerConfig {
    /// Returns the explicit Nix system identifier (e.g. `x86_64-linux`)
    /// when `arch` is configured, or `None` when the generated flake
    /// should track the evaluating host's architecture.
    pub fn explicit_nix_target_system(&self) -> Option<String> {
        self.arch
            .map(|arch| format!("{}-{}", arch.as_nix_arch(), self.os.as_nix_os()))
    }

    /// Returns the explicit Docker/OCI architecture identifier (e.g.
    /// `amd64` or `arm64`) when `arch` is configured, or `None` when the
    /// generated flake should track the evaluating host's architecture.
    pub fn explicit_docker_arch(&self) -> Option<&'static str> {
        self.arch.map(DockerTargetArch::as_docker_platform_arch)
    }

    /// Returns the explicit `docker run --platform` value (e.g.
    /// `linux/amd64`) when `arch` is configured, or `None` when Docker
    /// should match the host's native Linux architecture.
    pub fn explicit_docker_platform(&self) -> Option<String> {
        self.arch.map(|arch| {
            format!(
                "{}/{}",
                self.os.as_docker_platform_os(),
                arch.as_docker_platform_arch()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_linux_host_tracking_workspace_and_bridge() {
        let config = DockerContainerConfig::default();

        assert_eq!(config.os, DockerTargetOs::Linux);
        assert_eq!(config.arch, None);
        assert_eq!(config.workdir.as_str(), "/workspace");
        assert_eq!(config.network.as_str(), "bridge");
        assert!(config.ports.is_empty());
        assert_eq!(config.explicit_nix_target_system(), None);
        assert_eq!(config.explicit_docker_arch(), None);
        assert_eq!(config.explicit_docker_platform(), None);
    }

    #[test]
    fn derives_nix_system_and_docker_platform_when_arch_is_explicit() {
        let yaml = r#"
os: linux
arch: amd64
workdir: /app
network: none
ports:
  - "127.0.0.1:8080:8080"
"#;
        let config: DockerContainerConfig = serde_yaml::from_str(yaml).unwrap();

        assert_eq!(
            config.explicit_nix_target_system().as_deref(),
            Some("x86_64-linux")
        );
        assert_eq!(config.explicit_docker_arch(), Some("amd64"));
        assert_eq!(
            config.explicit_docker_platform().as_deref(),
            Some("linux/amd64")
        );
        assert_eq!(config.workdir.as_str(), "/app");
        assert_eq!(config.network.as_str(), "none");
        assert_eq!(config.ports.len(), 1);
    }

    #[test]
    fn rejects_unknown_fields_under_docker_config() {
        for bad_yaml in [
            "net: none\n",
            "networkMode: none\n",
            "workingDir: /app\n",
            "architecture: x86_64\n",
        ] {
            assert!(
                serde_yaml::from_str::<DockerContainerConfig>(bad_yaml).is_err(),
                "should reject misspelled docker field in {bad_yaml:?}"
            );
        }
    }

    #[test]
    fn cli_runtime_override_takes_precedence_over_yaml_runtime() {
        assert_eq!(
            resolve_effective_dev_shell_runtime(
                Some(DevShellRuntimeOverride::Docker),
                DevShellRuntime::Nix
            ),
            DevShellRuntime::Docker
        );
        assert_eq!(
            resolve_effective_dev_shell_runtime(
                Some(DevShellRuntimeOverride::Nix),
                DevShellRuntime::Docker
            ),
            DevShellRuntime::Nix
        );
        assert_eq!(
            resolve_effective_dev_shell_runtime(None, DevShellRuntime::Docker),
            DevShellRuntime::Docker
        );
        assert_eq!(
            resolve_effective_dev_shell_runtime(None, DevShellRuntime::Nix),
            DevShellRuntime::Nix
        );
    }
}
