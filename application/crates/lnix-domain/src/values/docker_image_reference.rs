use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;

/// Validated `name:tag` or `sha256:<hex>` image reference ready to be
/// passed to `docker image inspect`, `docker tag`, or `docker run`.
///
/// Invariants (checked at construction):
/// - non-empty
/// - does not start with `-` (cannot be misinterpreted as a CLI flag)
/// - contains only printable non-whitespace ASCII graphic characters
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DockerImageReference(String);

impl DockerImageReference {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_valid_docker_image_reference(value: &str) -> bool {
    !value.is_empty() && !value.starts_with('-') && value.chars().all(|c| c.is_ascii_graphic())
}

impl TryFrom<String> for DockerImageReference {
    type Error = ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !is_valid_docker_image_reference(&value) {
            return Err(ParseError::InvalidDockerImageReference(value));
        }
        Ok(Self(value))
    }
}

impl FromStr for DockerImageReference {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_string())
    }
}

impl From<DockerImageReference> for String {
    fn from(reference: DockerImageReference) -> Self {
        reference.0
    }
}

impl fmt::Display for DockerImageReference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_named_tags_and_sha256_image_ids() {
        for valid in [
            "lazynix-docker-devshell:latest",
            "lazynix-docker-devshell:0123456789abcdfghijklmnpqrsvwxyz",
            "sha256:0123456789abcdef",
            "ghcr.io/org/devshell:v1.0.0",
        ] {
            assert!(
                valid.parse::<DockerImageReference>().is_ok(),
                "should accept {valid}"
            );
        }
    }

    #[test]
    fn rejects_empty_whitespace_or_flag_like_references() {
        for invalid in ["", "-it", "--privileged", "image with space", "img\nnext"] {
            assert!(
                invalid.parse::<DockerImageReference>().is_err(),
                "should reject {invalid:?}"
            );
        }
    }
}
