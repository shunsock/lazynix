use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;

/// Target CPU architecture for a Docker DevShell image.
///
/// Accepts both Nix naming (`x86_64`, `aarch64`) and Docker naming
/// (`amd64`, `arm64`) during parsing, normalizing internally so that
/// Nix system strings and Docker `--platform` strings stay consistent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum DockerTargetArch {
    X86_64,
    Aarch64,
}

impl DockerTargetArch {
    /// Nix system architecture prefix (`x86_64` or `aarch64`).
    pub fn as_nix_arch(self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64",
            Self::Aarch64 => "aarch64",
        }
    }

    /// Docker/OCI platform architecture segment (`amd64` or `arm64`).
    pub fn as_docker_platform_arch(self) -> &'static str {
        match self {
            Self::X86_64 => "amd64",
            Self::Aarch64 => "arm64",
        }
    }
}

impl TryFrom<String> for DockerTargetArch {
    type Error = ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "x86_64" | "amd64" => Ok(Self::X86_64),
            "aarch64" | "arm64" => Ok(Self::Aarch64),
            _ => Err(ParseError::InvalidDockerTargetArch(value)),
        }
    }
}

impl FromStr for DockerTargetArch {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_string())
    }
}

impl From<DockerTargetArch> for String {
    fn from(arch: DockerTargetArch) -> Self {
        arch.as_nix_arch().to_string()
    }
}

impl fmt::Display for DockerTargetArch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_nix_arch())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_nix_and_docker_architecture_aliases() {
        assert_eq!(
            "x86_64".parse::<DockerTargetArch>().unwrap(),
            DockerTargetArch::X86_64
        );
        assert_eq!(
            "amd64".parse::<DockerTargetArch>().unwrap(),
            DockerTargetArch::X86_64
        );
        assert_eq!(
            "aarch64".parse::<DockerTargetArch>().unwrap(),
            DockerTargetArch::Aarch64
        );
        assert_eq!(
            "arm64".parse::<DockerTargetArch>().unwrap(),
            DockerTargetArch::Aarch64
        );
    }

    #[test]
    fn maps_to_nix_and_docker_platform_identifiers() {
        assert_eq!(DockerTargetArch::X86_64.as_nix_arch(), "x86_64");
        assert_eq!(DockerTargetArch::X86_64.as_docker_platform_arch(), "amd64");
        assert_eq!(DockerTargetArch::Aarch64.as_nix_arch(), "aarch64");
        assert_eq!(DockerTargetArch::Aarch64.as_docker_platform_arch(), "arm64");
    }

    #[test]
    fn rejects_unsupported_architectures() {
        for invalid in ["", "i686", "riscv64", "ARM64", "x86-64", "x86_64; rm -rf /"] {
            assert!(
                invalid.parse::<DockerTargetArch>().is_err(),
                "should reject {invalid:?}"
            );
        }
    }
}
