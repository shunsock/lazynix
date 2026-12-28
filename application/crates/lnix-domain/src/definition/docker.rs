use serde::{Deserialize, Serialize};

use crate::values::{
    DockerBindSourcePath, DockerContainerUser, DockerHiddenPath, DockerNetworkMode,
    DockerPortMapping, DockerTargetArch, DockerTargetOs, DockerVolumeName, DockerVolumeTargetPath,
    DockerWorkdirPath, EnvVarName,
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

/// A structured volume or bind mount entry declared under
/// `devShell.docker.volumes`.
///
/// Only structured mappings tagged by `type: volume` or `type: bind`
/// are accepted; shorthand `"src:dst"` strings are intentionally
/// rejected to avoid ambiguous volume-vs-bind semantics.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum DockerVolumeMount {
    /// Docker-managed named volume (e.g. persistent tool caches).
    Volume {
        source: DockerVolumeName,
        target: DockerVolumeTargetPath,
        #[serde(default)]
        readonly: bool,
    },
    /// Host filesystem bind mount. Relative paths resolve against the
    /// directory containing `lazynix.yaml`; `~` / `~/` expand against
    /// host `HOME`.
    Bind {
        source: DockerBindSourcePath,
        target: DockerVolumeTargetPath,
        #[serde(default)]
        readonly: bool,
        #[serde(default)]
        optional: bool,
    },
}

impl DockerVolumeMount {
    /// Returns the container destination path for this mount.
    pub fn target(&self) -> &DockerVolumeTargetPath {
        match self {
            Self::Volume { target, .. } | Self::Bind { target, .. } => target,
        }
    }

    /// Returns whether the mount is read-only inside the container.
    pub fn is_readonly(&self) -> bool {
        match self {
            Self::Volume { readonly, .. } | Self::Bind { readonly, .. } => *readonly,
        }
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

    #[serde(default)]
    pub readonly: bool,

    #[serde(default)]
    pub user: DockerContainerUser,

    #[serde(default)]
    pub pass_env: Vec<EnvVarName>,

    #[serde(default)]
    pub volumes: Vec<DockerVolumeMount>,

    /// Workspace entries that appear empty inside the container.
    #[serde(default)]
    pub hidden_paths: Vec<DockerHiddenPath>,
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
        assert!(!config.readonly);
        assert_eq!(config.user, DockerContainerUser::Root);
        assert!(config.pass_env.is_empty());
        assert!(config.volumes.is_empty());
        assert!(config.hidden_paths.is_empty());
        assert_eq!(config.explicit_nix_target_system(), None);
        assert_eq!(config.explicit_docker_arch(), None);
        assert_eq!(config.explicit_docker_platform(), None);
    }

    #[test]
    fn deserializes_readonly_user_pass_env_and_structured_volumes() {
        let yaml = r#"
readonly: true
user: host
passEnv:
  - GITHUB_TOKEN
  - OPENAI_API_KEY
volumes:
  - type: volume
    source: poc-uv-cache
    target: /home/lazynix/.cache/uv
  - type: bind
    source: ~/.gitconfig
    target: /home/lazynix/.gitconfig
    readonly: true
    optional: true
"#;
        let config: DockerContainerConfig = serde_yaml::from_str(yaml).unwrap();

        assert!(config.readonly);
        assert_eq!(config.user, DockerContainerUser::Host);
        assert_eq!(config.pass_env.len(), 2);
        assert_eq!(config.pass_env[0].as_str(), "GITHUB_TOKEN");
        assert_eq!(config.volumes.len(), 2);
        assert!(matches!(
            &config.volumes[0],
            DockerVolumeMount::Volume {
                source,
                target,
                readonly: false
            } if source.as_str() == "poc-uv-cache" && target.as_str() == "/home/lazynix/.cache/uv"
        ));
        assert!(matches!(
            &config.volumes[1],
            DockerVolumeMount::Bind {
                source,
                target,
                readonly: true,
                optional: true
            } if source.as_str() == "~/.gitconfig" && target.as_str() == "/home/lazynix/.gitconfig"
        ));
    }

    #[test]
    fn rejects_shorthand_volume_strings_and_optional_on_named_volumes() {
        let shorthand = "volumes:\n  - \"poc-uv-cache:/home/lazynix/.cache/uv\"\n";
        assert!(serde_yaml::from_str::<DockerContainerConfig>(shorthand).is_err());

        let optional_named_volume = r#"
volumes:
  - type: volume
    source: poc-uv-cache
    target: /home/lazynix/.cache/uv
    optional: true
"#;
        assert!(serde_yaml::from_str::<DockerContainerConfig>(optional_named_volume).is_err());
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
