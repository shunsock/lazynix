use std::fmt;
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;

/// Workspace-relative file or directory concealed from the container by
/// `docker.hiddenPaths` (e.g. `.env`, `config/secrets`).
///
/// Invariants (checked at construction):
/// - relative to the directory containing `lazynix.yaml`, naming an
///   entry below it (never the workspace itself)
/// - contains no `..` segment, so it cannot leave the workspace
/// - does not start with `~` or `$`, and contains no `*` or `?`: neither
///   expansion nor globbing happens, so accepting them would leave a
///   secret visible while the config looks correct
/// - contains no control characters
///
/// `.` segments and redundant or trailing `/` are normalized away.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DockerHiddenPath(String);

impl DockerHiddenPath {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns whether `workspace_relative_path` is this path or lies
    /// beneath it.
    pub fn covers(&self, workspace_relative_path: &str) -> bool {
        Path::new(workspace_relative_path.trim_start_matches("./")).starts_with(&self.0)
    }
}

fn normalize_docker_hidden_path(value: &str) -> Option<String> {
    if value.starts_with(['/', '~', '$'])
        || value
            .chars()
            .any(|c| c.is_control() || matches!(c, '*' | '?'))
    {
        return None;
    }
    let segments: Vec<&str> = value
        .split('/')
        .filter(|segment| !matches!(*segment, "" | "."))
        .collect();
    if segments.is_empty() || segments.contains(&"..") {
        return None;
    }
    Some(segments.join("/"))
}

impl TryFrom<String> for DockerHiddenPath {
    type Error = ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        normalize_docker_hidden_path(&value)
            .map(Self)
            .ok_or(ParseError::InvalidDockerHiddenPath(value))
    }
}

impl FromStr for DockerHiddenPath {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_string())
    }
}

impl From<DockerHiddenPath> for String {
    fn from(path: DockerHiddenPath) -> Self {
        path.0
    }
}

impl fmt::Display for DockerHiddenPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_workspace_relative_paths() {
        for (raw, normalized) in [
            (".env", ".env"),
            ("./.env", ".env"),
            ("config//secrets/", "config/secrets"),
            ("app/[id]/key.pem", "app/[id]/key.pem"),
        ] {
            assert_eq!(
                raw.parse::<DockerHiddenPath>().unwrap().as_str(),
                normalized
            );
        }
    }

    #[test]
    fn rejects_paths_that_would_silently_hide_nothing_or_escape() {
        for bad in [
            "",
            ".",
            "./",
            "/etc/passwd",
            "~/.ssh",
            "$HOME/.ssh",
            "../sibling",
            "a/../../b",
            "**/.env",
            ".env?",
            "a\nb",
        ] {
            assert!(
                matches!(
                    bad.parse::<DockerHiddenPath>(),
                    Err(ParseError::InvalidDockerHiddenPath(_))
                ),
                "should reject {bad:?}"
            );
        }
    }

    #[test]
    fn covers_itself_and_descendants_but_not_name_prefixes() {
        let hidden: DockerHiddenPath = "secrets".parse().unwrap();

        assert!(hidden.covers("secrets"));
        assert!(hidden.covers("./secrets/a.pem"));
        assert!(!hidden.covers("secrets-public"));
        assert!(!hidden.covers("app/secrets"));
    }
}
