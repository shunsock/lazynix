use serde::{Deserialize, Serialize};

use crate::values::EnvVarName;

/// The `env` section: dotenv files and inline environment variables.
///
/// `deny_unknown_fields` prevents a misspelled key (e.g. `dotEnv:`
/// instead of `dotenv:`) from silently being ignored.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Env {
    #[serde(default)]
    pub dotenv: Vec<DotenvEntry>,

    #[serde(default)]
    pub envvar: Vec<EnvVar>,
}

/// A single `env.dotenv` entry.
///
/// The plain string form (`- .env`) is required: validation fails when
/// the file is missing. The `{ path, optional: true }` form lets a file
/// be absent (e.g. a gitignored `.env.local`) — validation skips it and
/// the generated `shellHook` guards the `source` with `if [ -f ... ]`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(untagged, deny_unknown_fields)]
pub enum DotenvEntry {
    Required(String),
    Explicit {
        path: String,
        #[serde(default)]
        optional: bool,
    },
}

impl DotenvEntry {
    /// The dotenv file path, regardless of which form was used.
    pub fn path(&self) -> &str {
        match self {
            Self::Required(path) => path,
            Self::Explicit { path, .. } => path,
        }
    }

    /// Whether a missing file at [`Self::path`] should be tolerated
    /// instead of failing validation.
    pub fn is_optional(&self) -> bool {
        matches!(self, Self::Explicit { optional: true, .. })
    }
}

/// A single environment variable exported into the dev shell.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvVar {
    pub name: EnvVarName,
    pub value: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_dotenv_and_envvar() {
        let yaml = r#"
dotenv:
  - .env
envvar:
  - name: MY_VAR
    value: hello
"#;

        let env: Env = serde_yaml::from_str(yaml).unwrap();

        assert_eq!(env.dotenv, vec![DotenvEntry::Required(".env".to_string())]);
        assert_eq!(env.dotenv[0].path(), ".env");
        assert!(!env.dotenv[0].is_optional());
        assert_eq!(env.envvar.len(), 1);
        assert_eq!(env.envvar[0].name.as_str(), "MY_VAR");
        assert_eq!(env.envvar[0].value, "hello");
    }

    #[test]
    fn rejects_invalid_envvar_name_at_parse_time() {
        let yaml = r#"
envvar:
  - name: 123VAR
    value: test
"#;

        let result = serde_yaml::from_str::<Env>(yaml);

        let message = result.unwrap_err().to_string();
        assert!(
            message.contains("Invalid environment variable name"),
            "got: {message}"
        );
    }

    #[test]
    fn rejects_misspelled_dotenv_key_at_parse_time() {
        let yaml = r#"
dotEnv:
  - .env
"#;

        let result = serde_yaml::from_str::<Env>(yaml);

        let message = result.unwrap_err().to_string();
        assert!(
            message.contains("unknown field") && message.contains("dotEnv"),
            "got: {message}"
        );
    }

    #[test]
    fn deserializes_optional_dotenv_entry() {
        let yaml = r#"
dotenv:
  - .env
  - path: .env.local
    optional: true
"#;

        let env: Env = serde_yaml::from_str(yaml).unwrap();

        assert_eq!(env.dotenv.len(), 2);
        assert_eq!(env.dotenv[0].path(), ".env");
        assert!(!env.dotenv[0].is_optional());
        assert_eq!(env.dotenv[1].path(), ".env.local");
        assert!(env.dotenv[1].is_optional());
    }

    #[test]
    fn explicit_dotenv_entry_without_optional_defaults_to_required() {
        let yaml = r#"
dotenv:
  - path: .env
"#;

        let env: Env = serde_yaml::from_str(yaml).unwrap();

        assert_eq!(env.dotenv[0].path(), ".env");
        assert!(!env.dotenv[0].is_optional());
    }

    #[test]
    fn rejects_unknown_field_on_explicit_dotenv_entry() {
        let yaml = r#"
dotenv:
  - path: .env.local
    optionnal: true
"#;

        let result = serde_yaml::from_str::<Env>(yaml);

        assert!(result.is_err(), "expected typo'd key to be rejected");
    }

    #[test]
    fn rejects_unknown_field_on_envvar() {
        let yaml = r#"
name: MY_VAR
val: hello
"#;

        let result = serde_yaml::from_str::<EnvVar>(yaml);

        let message = result.unwrap_err().to_string();
        assert!(message.contains("unknown field"), "got: {message}");
    }
}
