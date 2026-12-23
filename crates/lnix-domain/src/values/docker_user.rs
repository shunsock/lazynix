use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;

/// User identity used to execute processes inside the Docker DevShell
/// container (`devShell.docker.user`).
///
/// Supported YAML values:
/// - `"root"` (default): run as the image default (`root`, `HOME=/root`).
/// - `"host"`: mirror the invoking Unix host user's `uid:gid` with a
///   writable non-root `HOME` (`/home/lazynix`).
/// - `"<uid>:<gid>"`: explicit numeric `UID:GID` (e.g. `"1000:1000"`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum DockerContainerUser {
    #[default]
    Root,
    Host,
    UidGid {
        uid: u32,
        gid: u32,
    },
}

fn parse_numeric_id(raw: &str) -> Option<u32> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u32>().ok()
}

impl TryFrom<String> for DockerContainerUser {
    type Error = ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "root" => Ok(Self::Root),
            "host" => Ok(Self::Host),
            raw => {
                let Some((uid_raw, gid_raw)) = raw.split_once(':') else {
                    return Err(ParseError::InvalidDockerUser(value));
                };
                if gid_raw.contains(':') {
                    return Err(ParseError::InvalidDockerUser(value));
                }
                let Some(uid) = parse_numeric_id(uid_raw) else {
                    return Err(ParseError::InvalidDockerUser(value));
                };
                let Some(gid) = parse_numeric_id(gid_raw) else {
                    return Err(ParseError::InvalidDockerUser(value));
                };
                Ok(Self::UidGid { uid, gid })
            }
        }
    }
}

impl FromStr for DockerContainerUser {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_string())
    }
}

impl From<DockerContainerUser> for String {
    fn from(user: DockerContainerUser) -> Self {
        user.to_string()
    }
}

impl fmt::Display for DockerContainerUser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Root => f.write_str("root"),
            Self::Host => f.write_str("host"),
            Self::UidGid { uid, gid } => write!(f, "{uid}:{gid}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_root_host_and_numeric_uid_gid() {
        assert_eq!(
            "root".parse::<DockerContainerUser>().unwrap(),
            DockerContainerUser::Root
        );
        assert_eq!(
            "host".parse::<DockerContainerUser>().unwrap(),
            DockerContainerUser::Host
        );
        assert_eq!(
            "1000:1000".parse::<DockerContainerUser>().unwrap(),
            DockerContainerUser::UidGid {
                uid: 1000,
                gid: 1000
            }
        );
        assert_eq!(
            "0:0".parse::<DockerContainerUser>().unwrap(),
            DockerContainerUser::UidGid { uid: 0, gid: 0 }
        );
        assert_eq!(DockerContainerUser::default(), DockerContainerUser::Root);
    }

    #[test]
    fn round_trips_display_and_serde() {
        for raw in ["root", "host", "501:20", "1000:1000"] {
            let parsed: DockerContainerUser = raw.parse().unwrap();
            assert_eq!(parsed.to_string(), raw);
            let yaml = serde_yaml::to_string(&parsed).unwrap();
            let reparsed: DockerContainerUser = serde_yaml::from_str(&yaml).unwrap();
            assert_eq!(reparsed, parsed);
        }
    }

    #[test]
    fn rejects_invalid_user_specs() {
        for bad in [
            "",
            "ROOT",
            "Host",
            "alice",
            "1000",
            "1000:",
            ":1000",
            "1000:1000:1000",
            "-1:1000",
            "+1000:1000",
            "1000:staff",
            "1000: 1000",
            "999999999999999999:0",
        ] {
            assert!(
                bad.parse::<DockerContainerUser>().is_err(),
                "should reject {bad:?}"
            );
        }
    }
}
