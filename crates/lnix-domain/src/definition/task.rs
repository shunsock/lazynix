use serde::{Deserialize, Serialize};

/// A user-defined task: a description and the commands to run.
///
/// `deny_unknown_fields` prevents a misspelled key (e.g. `command:`
/// instead of `commands:`) from silently being ignored.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskDef {
    #[serde(default)]
    pub description: Option<String>,

    pub commands: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_misspelled_commands_key_at_parse_time() {
        let yaml = r#"
command:
  - echo hi
"#;

        let result = serde_yaml::from_str::<TaskDef>(yaml);

        let message = result.unwrap_err().to_string();
        assert!(
            message.contains("unknown field") && message.contains("command"),
            "got: {message}"
        );
    }
}
