use std::fmt;
use std::net::Ipv4Addr;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;

/// Validated `docker run -p` port publish specification.
///
/// Accepted shapes:
/// - `HOST_PORT:CONTAINER_PORT` (e.g. `8080:8080`)
/// - `HOST_IP:HOST_PORT:CONTAINER_PORT` (e.g. `127.0.0.1:8080:80`)
/// - Either shape with optional `/tcp` or `/udp` suffix
///
/// Both ports must be integers in `1..=65535` without leading `+` or
/// whitespace.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DockerPortMapping(String);

impl DockerPortMapping {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_valid_port_number(segment: &str) -> bool {
    if segment.is_empty() || !segment.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    matches!(segment.parse::<u16>(), Ok(port) if port >= 1)
}

fn is_valid_docker_port_mapping(value: &str) -> bool {
    let port_part = match value.split_once('/') {
        Some((before_slash, "tcp" | "udp")) => before_slash,
        Some(_) => return false,
        None => value,
    };

    let segments: Vec<&str> = port_part.split(':').collect();
    match segments.as_slice() {
        [host_port, container_port] => {
            is_valid_port_number(host_port) && is_valid_port_number(container_port)
        }
        [host_ip, host_port, container_port] => {
            host_ip.parse::<Ipv4Addr>().is_ok()
                && is_valid_port_number(host_port)
                && is_valid_port_number(container_port)
        }
        _ => false,
    }
}

impl TryFrom<String> for DockerPortMapping {
    type Error = ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !is_valid_docker_port_mapping(&value) {
            return Err(ParseError::InvalidDockerPortMapping(value));
        }
        Ok(Self(value))
    }
}

impl FromStr for DockerPortMapping {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_string())
    }
}

impl From<DockerPortMapping> for String {
    fn from(mapping: DockerPortMapping) -> Self {
        mapping.0
    }
}

impl fmt::Display for DockerPortMapping {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_standard_port_mappings() {
        for valid in [
            "8080:8080",
            "3000:80",
            "8080:8080/tcp",
            "5353:5353/udp",
            "127.0.0.1:8080:8080",
            "0.0.0.0:443:8443/tcp",
            "1:65535",
        ] {
            assert!(
                valid.parse::<DockerPortMapping>().is_ok(),
                "should accept {valid}"
            );
        }
    }

    #[test]
    fn rejects_malformed_or_out_of_range_port_mappings() {
        for invalid in [
            "",
            "8080",
            "0:8080",
            "8080:0",
            "65536:80",
            "80:65536",
            "8080:8080/sctp",
            "8080:8080/tcp/udp",
            "localhost:8080:8080",
            "+8080:8080",
            "8080:8080 --privileged",
        ] {
            assert!(
                invalid.parse::<DockerPortMapping>().is_err(),
                "should reject {invalid:?}"
            );
        }
    }
}
