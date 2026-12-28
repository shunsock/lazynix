use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;

/// Top-level container directories whose entire subtree must never be
/// shadowed by a user volume mount (doing so breaks the Nix store, core
/// binaries, or kernel virtual filesystems).
const RESERVED_SUBTREE_ROOT_SEGMENTS: &[&str] = &[
    "nix", "bin", "sbin", "usr", "proc", "sys", "dev", "lib", "lib64",
];

/// Top-level directories that cannot be replaced wholesale (e.g.
/// mounting over `/etc` wipes `/etc/passwd` and CA certificates), though
/// targeting a specific child entry under them is permitted.
const RESERVED_EXACT_ROOT_SEGMENTS: &[&str] = &["etc"];

/// Docker named volume identifier (e.g. `poc-uv-cache`).
///
/// Follows Docker's volume naming rules: starts with an ASCII
/// alphanumeric character and contains only ASCII alphanumerics, `_`,
/// `.`, or `-`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DockerVolumeName(String);

impl DockerVolumeName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_valid_docker_volume_name(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphanumeric()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

impl TryFrom<String> for DockerVolumeName {
    type Error = ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !is_valid_docker_volume_name(&value) {
            return Err(ParseError::InvalidDockerVolumeName(value));
        }
        Ok(Self(value))
    }
}

impl FromStr for DockerVolumeName {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_string())
    }
}

impl From<DockerVolumeName> for String {
    fn from(name: DockerVolumeName) -> Self {
        name.0
    }
}

impl fmt::Display for DockerVolumeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Normalized absolute container mount destination for `docker.volumes`
/// (e.g. `/home/lazynix/.cache/uv`, `/root/.gitconfig`, `/data`).
///
/// Invariants (checked at construction):
/// - starts with `/` and is not `/` itself
/// - no trailing `/`, empty `//`, `.`, or `..` segments
/// - contains only ASCII alphanumerics, `/`, `_`, `-`, and `.`
/// - does not target or nest under `/nix`, `/bin`, `/sbin`, `/usr`,
///   `/proc`, `/sys`, `/dev`, `/lib`, `/lib64`, and does not target
///   `/etc` itself
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DockerVolumeTargetPath(String);

impl DockerVolumeTargetPath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_valid_docker_volume_target_path(value: &str) -> bool {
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
        || RESERVED_SUBTREE_ROOT_SEGMENTS.contains(&first_segment)
    {
        return false;
    }

    let rest: Vec<&str> = segments.collect();
    if rest.is_empty() && RESERVED_EXACT_ROOT_SEGMENTS.contains(&first_segment) {
        return false;
    }

    rest.into_iter()
        .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

impl TryFrom<String> for DockerVolumeTargetPath {
    type Error = ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !is_valid_docker_volume_target_path(&value) {
            return Err(ParseError::InvalidDockerVolumeTargetPath(value));
        }
        Ok(Self(value))
    }
}

impl FromStr for DockerVolumeTargetPath {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_string())
    }
}

impl From<DockerVolumeTargetPath> for String {
    fn from(path: DockerVolumeTargetPath) -> Self {
        path.0
    }
}

impl fmt::Display for DockerVolumeTargetPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Host source path for a `docker.volumes` entry with `type: bind`
/// (e.g. `./data`, `../shared`, `~/.gitconfig`, `/opt/datasets`).
///
/// Invariants (checked at construction):
/// - non-empty and not whitespace-only
/// - contains no NUL (`\0`) or newline (`\n`, `\r`) characters
/// - does not start with `$`: environment variable references such as
///   `$HOME/...` are not expanded, so they are rejected instead of being
///   silently resolved as a workspace-relative path; use `~/` instead
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DockerBindSourcePath(String);

impl DockerBindSourcePath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_valid_docker_bind_source_path(value: &str) -> bool {
    !value.trim().is_empty()
        && !value.starts_with('$')
        && !value.chars().any(|c| matches!(c, '\0' | '\n' | '\r'))
}

impl TryFrom<String> for DockerBindSourcePath {
    type Error = ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !is_valid_docker_bind_source_path(&value) {
            return Err(ParseError::InvalidDockerBindSourcePath(value));
        }
        Ok(Self(value))
    }
}

impl FromStr for DockerBindSourcePath {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_string())
    }
}

impl From<DockerBindSourcePath> for String {
    fn from(path: DockerBindSourcePath) -> Self {
        path.0
    }
}

impl fmt::Display for DockerBindSourcePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_name_accepts_valid_docker_identifiers() {
        for valid in ["uv-cache", "poc_cargo_target", "v1.2.3", "A0"] {
            assert!(valid.parse::<DockerVolumeName>().is_ok(), "accept {valid}");
        }
    }

    #[test]
    fn volume_name_rejects_paths_and_invalid_characters() {
        for invalid in [
            "",
            "-leading-dash",
            ".leading-dot",
            "_leading_underscore",
            "has/slash",
            "./relative",
            "has space",
            "has:colon",
            "has,comma",
        ] {
            assert!(
                invalid.parse::<DockerVolumeName>().is_err(),
                "reject {invalid:?}"
            );
        }
    }

    #[test]
    fn volume_target_path_accepts_home_root_cache_and_data_paths() {
        for valid in [
            "/home/lazynix/.cache/uv",
            "/home/lazynix/.gitconfig",
            "/root/.cache/uv",
            "/root/.gitconfig",
            "/data",
            "/var/cache/pip",
            "/tmp/scratch",
            "/etc/custom.conf",
        ] {
            assert!(
                valid.parse::<DockerVolumeTargetPath>().is_ok(),
                "accept {valid}"
            );
        }
    }

    #[test]
    fn volume_target_path_rejects_reserved_subtrees_and_malformed_paths() {
        for invalid in [
            "",
            "/",
            "/data/",
            "//data",
            "data",
            "./data",
            "/data/../etc",
            "/data/.",
            "/nix",
            "/nix/store",
            "/bin",
            "/bin/sh",
            "/sbin/init",
            "/usr/bin",
            "/etc",
            "/proc/1",
            "/sys/fs",
            "/dev/null",
            "/lib/x",
            "/lib64/x",
            "/data with space",
            "/data,comma",
            "/data:colon",
        ] {
            assert!(
                invalid.parse::<DockerVolumeTargetPath>().is_err(),
                "reject {invalid:?}"
            );
        }
    }

    #[test]
    fn bind_source_path_accepts_host_paths_and_rejects_control_chars() {
        for valid in [
            "./data",
            "../shared",
            "~/.gitconfig",
            "~",
            "/opt/datasets",
            "/Users/dev/My Folder:v1",
        ] {
            assert!(
                valid.parse::<DockerBindSourcePath>().is_ok(),
                "accept {valid}"
            );
        }

        for invalid in [
            "",
            "   ",
            "foo\nbar",
            "foo\rbar",
            "foo\0bar",
            "$HOME/.gitconfig",
            "${HOME}/.gitconfig",
            "$XDG_CONFIG_HOME/gh",
        ] {
            assert!(
                invalid.parse::<DockerBindSourcePath>().is_err(),
                "reject {invalid:?}"
            );
        }
    }
}
