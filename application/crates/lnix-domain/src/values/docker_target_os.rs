use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;

/// Target operating system for a Docker DevShell image.
///
/// Nix's `dockerTools.buildLayeredImage` produces Linux OCI images, so
/// only `linux` is currently valid. Modelling this as a dedicated value
/// object surfaces clear validation messages for unsupported values
/// (e.g. `darwin` or `windows`) while keeping the schema extensible.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum DockerTargetOs {
    #[default]
    Linux,
}

impl DockerTargetOs {
    /// Nix system OS suffix (`linux`).
    pub fn as_nix_os(self) -> &'static str {
        match self {
            Self::Linux => "linux",
        }
    }

    /// Docker/OCI platform OS segment (`linux`).
    pub fn as_docker_platform_os(self) -> &'static str {
        match self {
            Self::Linux => "linux",
        }
    }
}

impl TryFrom<String> for DockerTargetOs {
    type Error = ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "linux" => Ok(Self::Linux),
            _ => Err(ParseError::UnsupportedDockerTargetOs(value)),
        }
    }
}

impl FromStr for DockerTargetOs {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_string())
    }
}

impl From<DockerTargetOs> for String {
    fn from(os: DockerTargetOs) -> Self {
        os.as_nix_os().to_string()
    }
}

impl fmt::Display for DockerTargetOs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_nix_os())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_linux_and_defaults_to_linux() {
        assert_eq!(
            "linux".parse::<DockerTargetOs>().unwrap(),
            DockerTargetOs::Linux
        );
        assert_eq!(DockerTargetOs::default(), DockerTargetOs::Linux);
        assert_eq!(DockerTargetOs::Linux.as_nix_os(), "linux");
        assert_eq!(DockerTargetOs::Linux.as_docker_platform_os(), "linux");
    }

    #[test]
    fn rejects_non_linux_target_os() {
        for invalid in ["", "darwin", "macos", "windows", "Linux"] {
            let err = invalid.parse::<DockerTargetOs>().unwrap_err();
            assert!(
                matches!(err, ParseError::UnsupportedDockerTargetOs(_)),
                "should reject {invalid:?}"
            );
        }
    }
}
