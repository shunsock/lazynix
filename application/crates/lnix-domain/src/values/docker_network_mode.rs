use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;

/// Default Docker network mode (`bridge`).
const DEFAULT_DOCKER_NETWORK_MODE: &str = "bridge";

/// Docker container `--network` value (`bridge`, `none`, `host`, or a
/// custom Docker network name).
///
/// Invariant: starts with an ASCII alphanumeric character and contains
/// only ASCII alphanumerics, `_`, `.`, or `-`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DockerNetworkMode(String);

impl DockerNetworkMode {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns `true` for modes in which Docker drops `-p` port
    /// publishing: `none` has no network to publish on, and `host`
    /// shares the host's network stack so mappings are discarded.
    pub fn discards_published_ports(&self) -> bool {
        matches!(self.0.as_str(), "none" | "host")
    }
}

impl Default for DockerNetworkMode {
    fn default() -> Self {
        Self(DEFAULT_DOCKER_NETWORK_MODE.to_string())
    }
}

fn is_valid_docker_network_mode(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

impl TryFrom<String> for DockerNetworkMode {
    type Error = ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !is_valid_docker_network_mode(&value) {
            return Err(ParseError::InvalidDockerNetworkMode(value));
        }
        Ok(Self(value))
    }
}

impl FromStr for DockerNetworkMode {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_string())
    }
}

impl From<DockerNetworkMode> for String {
    fn from(mode: DockerNetworkMode) -> Self {
        mode.0
    }
}

impl fmt::Display for DockerNetworkMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_builtin_and_custom_network_names() {
        for valid in ["bridge", "none", "host", "my_custom-net.1"] {
            assert!(
                valid.parse::<DockerNetworkMode>().is_ok(),
                "should accept {valid}"
            );
        }
        assert_eq!(DockerNetworkMode::default().as_str(), "bridge");
    }

    #[test]
    fn only_none_and_host_discard_published_ports() {
        let discards = |mode: &str| {
            mode.parse::<DockerNetworkMode>()
                .unwrap()
                .discards_published_ports()
        };

        assert!(discards("none"));
        assert!(discards("host"));
        assert!(!discards("bridge"));
        assert!(!discards("my_custom-net.1"));
    }

    #[test]
    fn rejects_invalid_or_flag_like_network_names() {
        for invalid in [
            "",
            "-privileged",
            "net with space",
            "container:foo",
            "net;id",
        ] {
            assert!(
                invalid.parse::<DockerNetworkMode>().is_err(),
                "should reject {invalid:?}"
            );
        }
    }
}
