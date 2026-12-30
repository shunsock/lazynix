use std::fmt;

use serde::de::value::MapAccessDeserializer;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::definition::docker::{DevShellRuntime, DockerContainerConfig};
use crate::definition::runtime::DeclaredRuntimes;
use crate::error::RuntimeDeclarationError;

/// The `nix:` declaration. It has no settings yet, but stays a struct so a
/// misspelled key inside it is rejected instead of ignored.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct NixSettings {}

/// The map form of `devShell.runtime`, exactly as written in YAML.
///
/// `nix` and `docker` are `Some` whenever the key is present, even when its
/// value is empty (`nix:`), because writing the key is what declares it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeMap {
    #[serde(default, deserialize_with = "declared")]
    nix: Option<NixSettings>,

    #[serde(default, deserialize_with = "declared")]
    docker: Option<DockerContainerConfig>,

    #[serde(default)]
    default: Option<DevShellRuntime>,
}

/// Maps a present key to `Some`, turning an empty value into the defaults.
fn declared<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de> + Default,
    D: Deserializer<'de>,
{
    Ok(Some(
        Option::<T>::deserialize(deserializer)?.unwrap_or_default(),
    ))
}

/// `devShell.runtime` as written in YAML, before the declaration is checked.
///
/// Deserializing a string is an error on purpose: `runtime: docker` was the
/// 0.8.0 way to pick a backend and now has to be rewritten as a declaration.
#[derive(Debug)]
pub(super) struct RawRuntime(RuntimeMap);

impl<'de> Deserialize<'de> for RawRuntime {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RuntimeVisitor;

        impl<'de> Visitor<'de> for RuntimeVisitor {
            type Value = RawRuntime;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a map declaring `nix:` and/or `docker:` under `runtime`")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<RawRuntime, E> {
                let hint = match value {
                    "nix" => "write `nix: {}` under `runtime:` instead",
                    "docker" => "write `docker:` under `runtime:` instead",
                    _ => "write `nix: {}` and/or `docker:` under `runtime:` instead",
                };
                Err(E::custom(RuntimeDeclarationError::LegacyRuntimeValue {
                    value: value.to_string(),
                    hint,
                }))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<RawRuntime, A::Error> {
                RuntimeMap::deserialize(MapAccessDeserializer::new(map)).map(RawRuntime)
            }
        }

        deserializer.deserialize_any(RuntimeVisitor)
    }
}

impl TryFrom<RawRuntime> for DeclaredRuntimes {
    type Error = RuntimeDeclarationError;

    fn try_from(RawRuntime(map): RawRuntime) -> Result<Self, Self::Error> {
        match (map.nix, map.docker, map.default) {
            (None, None, _) => Err(RuntimeDeclarationError::NothingDeclared),
            (Some(_), None, None | Some(DevShellRuntime::Nix)) => Ok(Self::Nix),
            (Some(_), None, Some(DevShellRuntime::Docker)) => {
                Err(RuntimeDeclarationError::DefaultNotDeclared("docker"))
            }
            (None, Some(docker), None | Some(DevShellRuntime::Docker)) => Ok(Self::Docker(docker)),
            (None, Some(_), Some(DevShellRuntime::Nix)) => {
                Err(RuntimeDeclarationError::DefaultNotDeclared("nix"))
            }
            (Some(_), Some(docker), Some(default)) => Ok(Self::Both { default, docker }),
            (Some(_), Some(_), None) => Err(RuntimeDeclarationError::DefaultRequired),
        }
    }
}
