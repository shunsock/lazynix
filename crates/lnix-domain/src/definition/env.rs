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
    pub dotenv: Vec<String>,

    #[serde(default)]
    pub envvar: Vec<EnvVar>,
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

        assert_eq!(env.dotenv, vec![".env"]);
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
