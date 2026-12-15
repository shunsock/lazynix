//! Task-command assembly: CLI-argument interpolation and discovery.

use std::collections::HashMap;

use crate::definition::TaskDef;
use crate::values::TaskName;

/// A task's name and description, as surfaced for discovery (`lnix
/// task` with no name, and the "not found" error's suggestion list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSummary {
    pub name: TaskName,
    pub description: Option<String>,
}

/// Lists `tasks` sorted by name.
///
/// `HashMap` iteration order is unspecified, so discovery output
/// would otherwise vary between runs on the same config; sorting
/// makes it deterministic.
pub fn list_tasks(tasks: &HashMap<TaskName, TaskDef>) -> Vec<TaskSummary> {
    let mut summaries: Vec<TaskSummary> = tasks
        .iter()
        .map(|(name, def)| TaskSummary {
            name: name.clone(),
            description: def.description.clone(),
        })
        .collect();
    summaries.sort_by(|a, b| a.name.as_str().cmp(b.name.as_str()));
    summaries
}

/// Interpolates CLI arguments into command templates
///
/// Replaces `{{.CLI_ARGS}}` placeholder with the provided CLI arguments.
/// Each argument is wrapped in POSIX single quotes (see [`quote_posix`])
/// before the arguments are joined with spaces, so an argument reaches
/// the shell as a literal value and is never re-interpreted by it —
/// shell metacharacters in CLI arguments (`;`, `$()`, backticks, etc.)
/// cannot escape into command injection this way. The command template
/// itself is trusted, author-written shell and is left untouched.
///
/// An empty-string argument is quoted into `''` and keeps its own
/// positional slot (`$#` grows by one for it); the previous, unquoted
/// join instead let it vanish from the expanded command line.
///
/// CONSTRAINT: templates must not wrap `{{.CLI_ARGS}}` in their own
/// quotes.
/// REASON: each argument is already quoted, so an extra pair turns
/// `echo "{{.CLI_ARGS}}"`'s `a b` output into `'a b'`.
///
/// # Arguments
///
/// * `command_list` - List of command strings that may contain `{{.CLI_ARGS}}` placeholder
/// * `cli_args` - List of CLI arguments to interpolate
///
/// # Returns
///
/// A new vector of commands with placeholders replaced by quoted CLI arguments
///
/// # Examples
///
/// ```
/// use lnix_domain::interpolate_command;
///
/// let commands = vec!["uv run python {{.CLI_ARGS}}".to_string()];
/// let args = vec!["main.py".to_string(), "--verbose".to_string()];
/// let result = interpolate_command(&commands, &args);
/// assert_eq!(result, vec!["uv run python 'main.py' '--verbose'"]);
/// ```
pub fn interpolate_command(command_list: &[String], cli_args: &[String]) -> Vec<String> {
    let args_str = cli_args
        .iter()
        .map(|arg| quote_posix(arg))
        .collect::<Vec<_>>()
        .join(" ");
    command_list
        .iter()
        .map(|cmd| cmd.replace("{{.CLI_ARGS}}", &args_str))
        .collect()
}

/// `true` when `cli_args` were supplied but none of `command_list`
/// contains the `{{.CLI_ARGS}}` placeholder, meaning
/// [`interpolate_command`] would drop every argument on the floor.
///
/// Used to warn the caller instead of silently discarding arguments
/// the user explicitly typed (e.g. `lnix task build --release`).
pub fn cli_args_would_be_dropped(command_list: &[String], cli_args: &[String]) -> bool {
    !cli_args.is_empty() && !command_list.iter().any(|cmd| cmd.contains("{{.CLI_ARGS}}"))
}

/// Wraps `arg` in POSIX single quotes so a shell treats it as one literal
/// value, regardless of any metacharacters it contains.
///
/// Embedded single quotes are escaped with the standard `'\''` sequence
/// (close quote, escaped quote, reopen quote), since a single-quoted
/// string cannot contain a literal `'`.
fn quote_posix(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task_def(description: Option<&str>) -> TaskDef {
        TaskDef {
            description: description.map(str::to_string),
            commands: vec!["echo hi".to_string()],
        }
    }

    #[test]
    fn list_tasks_sorts_by_name() {
        let mut tasks = HashMap::new();
        tasks.insert("zeta".parse().unwrap(), task_def(None));
        tasks.insert("alpha".parse().unwrap(), task_def(Some("first")));
        tasks.insert("mid".parse().unwrap(), task_def(None));

        let summaries = list_tasks(&tasks);

        let names: Vec<&str> = summaries.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "mid", "zeta"]);
    }

    #[test]
    fn list_tasks_preserves_each_descriptions() {
        let mut tasks = HashMap::new();
        tasks.insert("build".parse().unwrap(), task_def(Some("Compile")));
        tasks.insert("clean".parse().unwrap(), task_def(None));

        let summaries = list_tasks(&tasks);

        assert_eq!(
            summaries,
            vec![
                TaskSummary {
                    name: "build".parse().unwrap(),
                    description: Some("Compile".to_string()),
                },
                TaskSummary {
                    name: "clean".parse().unwrap(),
                    description: None,
                },
            ]
        );
    }

    #[test]
    fn list_tasks_on_empty_map_is_empty() {
        let tasks: HashMap<TaskName, TaskDef> = HashMap::new();

        assert!(list_tasks(&tasks).is_empty());
    }

    #[test]
    fn test_interpolate_with_placeholder() {
        let commands = vec!["uv run python {{.CLI_ARGS}}".to_string()];
        let args = vec!["main.py".to_string(), "--verbose".to_string()];
        let result = interpolate_command(&commands, &args);
        assert_eq!(result, vec!["uv run python 'main.py' '--verbose'"]);
    }

    #[test]
    fn test_interpolate_without_placeholder() {
        let commands = vec!["cargo build".to_string()];
        let args = vec!["--release".to_string()];
        let result = interpolate_command(&commands, &args);
        assert_eq!(result, vec!["cargo build"]);
    }

    #[test]
    fn test_interpolate_empty_args() {
        let commands = vec!["uv run python {{.CLI_ARGS}}".to_string()];
        let args: Vec<String> = vec![];
        let result = interpolate_command(&commands, &args);
        assert_eq!(result, vec!["uv run python "]);
    }

    #[test]
    fn test_interpolate_quotes_empty_string_argument() {
        let commands = vec!["echo {{.CLI_ARGS}}".to_string()];
        let args = vec!["".to_string()];
        let result = interpolate_command(&commands, &args);
        assert_eq!(result, vec!["echo ''"]);
    }

    #[test]
    fn test_interpolate_escapes_embedded_single_quote() {
        let commands = vec!["echo {{.CLI_ARGS}}".to_string()];
        let args = vec!["it's".to_string()];
        let result = interpolate_command(&commands, &args);
        assert_eq!(result, vec!["echo 'it'\\''s'"]);
    }

    #[test]
    fn test_interpolate_multiple_commands() {
        let commands = vec![
            "echo Starting {{.CLI_ARGS}}".to_string(),
            "python {{.CLI_ARGS}}".to_string(),
            "echo Finished".to_string(),
        ];
        let args = vec!["app.py".to_string(), "--debug".to_string()];
        let result = interpolate_command(&commands, &args);
        assert_eq!(
            result,
            vec![
                "echo Starting 'app.py' '--debug'",
                "python 'app.py' '--debug'",
                "echo Finished"
            ]
        );
    }

    #[test]
    fn test_interpolate_special_chars() {
        let commands = vec!["echo {{.CLI_ARGS}}".to_string()];
        let args = vec![
            "file with spaces.txt".to_string(),
            "--option=value".to_string(),
        ];
        let result = interpolate_command(&commands, &args);
        assert_eq!(result, vec!["echo 'file with spaces.txt' '--option=value'"]);
    }

    #[test]
    fn test_interpolate_multiple_placeholders() {
        let commands = vec!["echo {{.CLI_ARGS}} and {{.CLI_ARGS}} again".to_string()];
        let args = vec!["test".to_string()];
        let result = interpolate_command(&commands, &args);
        assert_eq!(result, vec!["echo 'test' and 'test' again"]);
    }

    #[test]
    fn test_interpolate_no_commands() {
        let commands: Vec<String> = vec![];
        let args = vec!["arg1".to_string()];
        let result = interpolate_command(&commands, &args);
        assert_eq!(result, Vec::<String>::new());
    }

    #[test]
    fn cli_args_would_be_dropped_when_args_given_but_no_placeholder() {
        let commands = vec!["cargo build".to_string()];
        let args = vec!["--release".to_string()];

        assert!(cli_args_would_be_dropped(&commands, &args));
    }

    #[test]
    fn cli_args_would_not_be_dropped_when_placeholder_present() {
        let commands = vec!["cargo build {{.CLI_ARGS}}".to_string()];
        let args = vec!["--release".to_string()];

        assert!(!cli_args_would_be_dropped(&commands, &args));
    }

    #[test]
    fn cli_args_would_not_be_dropped_when_no_args_given() {
        let commands = vec!["cargo build".to_string()];
        let args: Vec<String> = vec![];

        assert!(!cli_args_would_be_dropped(&commands, &args));
    }

    #[test]
    fn cli_args_would_not_be_dropped_when_only_some_commands_have_the_placeholder() {
        let commands = vec!["echo start".to_string(), "echo {{.CLI_ARGS}}".to_string()];
        let args = vec!["value".to_string()];

        assert!(!cli_args_would_be_dropped(&commands, &args));
    }

    #[test]
    fn test_interpolate_blocks_shell_metacharacters_via_quoting() {
        let commands = vec!["echo {{.CLI_ARGS}}".to_string()];
        let args = vec![
            "; rm -rf /".to_string(),
            "$(whoami)".to_string(),
            "`whoami`".to_string(),
        ];
        let result = interpolate_command(&commands, &args);
        assert_eq!(result, vec!["echo '; rm -rf /' '$(whoami)' '`whoami`'"]);
    }

    /// Medium test: spawns the real `sh` process so the interpolated
    /// command is actually re-parsed by a POSIX shell. A `small` test
    /// (pure string comparison) cannot observe whether a shell would
    /// re-interpret the metacharacters, which is the exact failure mode
    /// of the original vulnerability.
    #[test]
    fn test_interpolate_reaches_sh_as_literal_argv_not_reinterpreted() {
        let commands = vec!["printf '%s\\n' {{.CLI_ARGS}}".to_string()];
        let args = vec!["; echo pwned".to_string(), "$(echo x)".to_string()];
        let command = interpolate_command(&commands, &args).remove(0);

        let output = std::process::Command::new("sh")
            .arg("-c")
            .arg(&command)
            .output()
            .expect("sh should be available to run this test");

        // NOTE: a bare "pwned"/"x" line means the shell re-ran args.
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout, "; echo pwned\n$(echo x)\n");
    }
}
