use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;

/// Default container workdir and workspace bind-mount destination.
pub const DEFAULT_DOCKER_WORKDIR_PATH: &str = "/workspace";

/// Top-level container directories owned by the OS / Nix runtime that
/// must never be shadowed by the host workspace bind mount.
const RESERVED_CONTAINER_ROOT_SEGMENTS: &[&str] = &[
    "nix", "bin", "sbin", "usr", "etc", "proc", "sys", "dev", "tmp", "root", "var", "lib", "lib64",
    "run",
];

/// Absolute container working directory path (e.g. `/workspace`).
///
/// Invariants (checked at construction):
/// - starts with `/` and is not `/` itself
/// - no trailing `/` or empty `//` segments
/// - no `.` or `..` segments
/// - contains only ASCII alphanumerics, `/`, `_`, `-`, and `.`
/// - does not target or nest under reserved system/Nix directories
///   (`/nix`, `/bin`, `/etc`, `/tmp`, `/root`, ...) so bind-mounting the
///   host workspace can never shadow `/nix/store` or the container
///   entrypoint
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DockerWorkdirPath(String);

impl DockerWorkdirPath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for DockerWorkdirPath {
    fn default() -> Self {
        Self(DEFAULT_DOCKER_WORKDIR_PATH.to_string())
    }
}

fn is_valid_docker_workdir_path(value: &str) -> bool {
    let Some(without_leading_slash) = value.strip_prefix('/') else {
        return false;
    };
    if without_leading_slash.is_empty() {
        return false;
    }
    if !without_leading_slash
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '.'))
    {
        return false;
    }

    let mut segments = without_leading_slash.split('/');
    let Some(first_segment) = segments.next() else {
        return false;
    };
    if first_segment.is_empty()
        || first_segment == "."
        || first_segment == ".."
        || RESERVED_CONTAINER_ROOT_SEGMENTS.contains(&first_segment)
    {
        return false;
    }

    segments.all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

impl TryFrom<String> for DockerWorkdirPath {
    type Error = ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !is_valid_docker_workdir_path(&value) {
            return Err(ParseError::InvalidDockerWorkdirPath(value));
        }
        Ok(Self(value))
    }
}

impl FromStr for DockerWorkdirPath {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_string())
    }
}

impl From<DockerWorkdirPath> for String {
    fn from(path: DockerWorkdirPath) -> Self {
        path.0
    }
}

impl fmt::Display for DockerWorkdirPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_clean_non_reserved_absolute_paths() {
        for valid in [
            "/workspace",
            "/app",
            "/src/project",
            "/home/dev/project_1-2.0",
            "/opt/myapp",
        ] {
            assert!(
                valid.parse::<DockerWorkdirPath>().is_ok(),
                "should accept {valid}"
            );
        }
        assert_eq!(DockerWorkdirPath::default().as_str(), "/workspace");
    }

    #[test]
    fn rejects_root_reserved_system_dirs_traversal_and_unnormalized_paths() {
        for invalid in [
            "",
            "/",
            "/workspace/",
            "//workspace",
            "/. ",
            "/.",
            "/workspace/.",
            "workspace",
            "./workspace",
            "/workspace/../etc",
            "/..",
            "/nix",
            "/nix/store",
            "/bin",
            "/usr/local",
            "/etc",
            "/tmp",
            "/root",
            "/work space",
            "/work:dir",
            "/work\"dir",
            "/work${nix}",
        ] {
            assert!(
                invalid.parse::<DockerWorkdirPath>().is_err(),
                "should reject {invalid:?}"
            );
        }
    }
}
