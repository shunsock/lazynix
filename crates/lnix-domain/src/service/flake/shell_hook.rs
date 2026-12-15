//! Composes the dev shell's `shellHook` from its ordered fragments.
//!
//! Order is significant: dotenv files load first, then explicit env
//! vars, then shell aliases, then the user's own hook lines, and
//! finally the test-runner block (when in test mode).

use crate::{DevShellDefinition, DotenvEntry, EnvVar};

use super::path::resolve_path;
use super::test_runner::render_test_execution;

fn render_dotenv_loading(dotenv_files: &[DotenvEntry]) -> String {
    dotenv_files
        .iter()
        .map(|entry| {
            let file = entry.path();
            let resolved_path = resolve_path(file);
            let load = format!(
                "            set -a\n            source \"{}\"\n            set +a",
                resolved_path
            );
            if entry.is_optional() {
                format!(
                    "            # Load dotenv file (optional): {file}\n            if [ -f \"{resolved_path}\" ]; then\n{indented}\n            fi",
                    file = file,
                    resolved_path = resolved_path,
                    indented = indent(&load, "    ")
                )
            } else {
                format!("            # Load dotenv file: {file}\n{load}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Prepends `prefix` to every line of `text`, used to nest the
/// unconditional dotenv-loading snippet inside an `if [ -f ... ]` guard
/// without duplicating its body.
fn indent(text: &str, prefix: &str) -> String {
    text.lines()
        .map(|line| format!("{prefix}{line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Escapes `value` for a double-quoted shell string: `\` must be
/// escaped before `"` and `` ` ``, or the backslashes inserted for
/// those would themselves be re-escaped.
///
/// `$` is deliberately left untouched: `export NAME="value"` keeps `$`
/// expansion working, which users rely on for values such as
/// `$PWD/bin:$PATH` (see README/document "envvar" section).
fn escape_envvar_value(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
}

fn render_envvar_export(envvars: &[EnvVar]) -> String {
    envvars
        .iter()
        .map(|envvar| {
            format!(
                "            export {}=\"{}\"",
                envvar.name,
                escape_envvar_value(&envvar.value)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn render_shell_alias_loading(alias_files: &[String]) -> String {
    alias_files
        .iter()
        .map(|file| {
            let resolved_path = resolve_path(file);
            format!(
                r#"            # Load shell aliases: {}
            if [ -f "{}" ]; then
                eval "$(grep -E '^[[:space:]]*alias ' "{}" 2>/dev/null || true)"
            fi"#,
                file, resolved_path, resolved_path
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn render_user_hook(shell_hook: &[String]) -> String {
    // CONSTRAINT: this default banner line must redirect to stderr。
    // REASON: it runs before `<cmd>`, so stdout would leak into it。
    if shell_hook.is_empty() {
        return String::from("            echo \"Welcome to LazyNix DevShell!\" >&2");
    }
    shell_hook
        .iter()
        .map(|cmd| format!("            {}", cmd))
        .collect::<Vec<_>>()
        .join("\n")
}

fn render_test_block(tests: &[String]) -> String {
    let test_execution = render_test_execution(tests);
    if test_execution.is_empty() {
        return String::new();
    }
    format!(
        r#"if [ "$LAZYNIX_TEST_MODE" = "1" ]; then
{}
fi"#,
        test_execution
    )
}

/// Shared `let`-binding name referenced by both `devShells.default`
/// (`shellHook`) and the Docker image's init script.
pub(super) const SHARED_SHELL_HOOK_SCRIPT_BINDING: &str = "lazynixShellHookScript";

/// Escapes `body` so it survives verbatim inside a Nix indented string
/// (`'' ... ''`): every `'` could otherwise close the string early
/// (e.g. a hook line doing `echo ''`), and every `${` could otherwise
/// trigger Nix antiquotation (e.g. `${HOME}` raising "undefined
/// variable HOME") instead of staying a shell parameter expansion. A
/// bare `$` (as in `$PWD`, `$(cmd)`, `$((expr))`) is never special in
/// Nix and is left untouched, keeping generated scripts readable.
///
/// CONSTRAINT: `'` must be escaped one character at a time via Nix's
/// per-character form `''\'`, never by pairing up runs of `''` into
/// `'''`.
/// REASON: pairing is ambiguous whenever an odd number of quotes
/// immediately precedes `${`; confirmed broken via `nix eval`.
fn escape_for_nix_indented_string(body: &str) -> String {
    let mut escaped = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' => escaped.push_str(r"''\'"),
            '$' if chars.peek() == Some(&'{') => escaped.push_str(r"''\$"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Renders the `let` binding `lazynixShellHookScript = '' ... '';`.
pub(super) fn render_shared_shell_hook_let_binding(config: &DevShellDefinition) -> String {
    let body = escape_for_nix_indented_string(&compose_shell_hook(config));
    format!("        {SHARED_SHELL_HOOK_SCRIPT_BINDING} = ''\n{body}\n        '';")
}

/// Assembles the full `shellHook` body in fragment order.
pub(super) fn compose_shell_hook(config: &DevShellDefinition) -> String {
    let dev_shell = &config.dev_shell;
    let env = dev_shell.env.as_ref();

    let fragments = [
        env.map(|e| render_dotenv_loading(&e.dotenv))
            .unwrap_or_default(),
        env.map(|e| render_envvar_export(&e.envvar))
            .unwrap_or_default(),
        render_shell_alias_loading(&dev_shell.shell_alias),
        render_user_hook(&dev_shell.shell_hook),
        render_test_block(&dev_shell.test),
    ];

    fragments
        .into_iter()
        .filter(|fragment| !fragment.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_from_yaml(yaml: &str) -> DevShellDefinition {
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn defaults_to_welcome_message_when_empty() {
        let config = config_from_yaml("devShell:\n  package:\n    stable:\n      - name: bash\n");

        let hook = compose_shell_hook(&config);

        assert_eq!(
            hook,
            "            echo \"Welcome to LazyNix DevShell!\" >&2"
        );
    }

    #[test]
    fn orders_dotenv_then_envvar_then_alias_then_user_hook() {
        let config = config_from_yaml(
            r#"
devShell:
  package:
    stable:
      - name: bash
  shellHook:
    - echo 'user hook'
  shellAlias:
    - ./aliases.sh
  env:
    dotenv:
      - .env
    envvar:
      - name: TEST
        value: value
"#,
        );

        let hook = compose_shell_hook(&config);

        let dotenv_pos = hook.find("Load dotenv").unwrap();
        let envvar_pos = hook.find("export TEST=").unwrap();
        let alias_pos = hook.find("Load shell aliases").unwrap();
        let user_pos = hook.find("echo 'user hook'").unwrap();
        assert!(dotenv_pos < envvar_pos);
        assert!(envvar_pos < alias_pos);
        assert!(alias_pos < user_pos);
    }

    #[test]
    fn alias_grep_pattern_matches_indented_alias_lines() {
        // SEE: indented alias lines must still match; a bare
        // `grep '^alias '` would silently drop them.
        let config = config_from_yaml(
            r#"
devShell:
  package:
    stable:
      - name: bash
  shellAlias:
    - ./aliases.sh
"#,
        );

        let hook = compose_shell_hook(&config);

        assert!(hook.contains("grep -E '^[[:space:]]*alias '"));
    }

    #[test]
    fn quotes_envvar_value_containing_whitespace() {
        let config = config_from_yaml(
            r#"
devShell:
  package:
    stable:
      - name: bash
  env:
    envvar:
      - name: GREETING
        value: hello world
"#,
        );

        let hook = compose_shell_hook(&config);

        assert!(hook.contains("export GREETING=\"hello world\""));
    }

    #[test]
    fn quotes_envvar_value_containing_shell_metacharacters() {
        let config = config_from_yaml(
            r#"
devShell:
  package:
    stable:
      - name: bash
  env:
    envvar:
      - name: DATABASE_URL
        value: "postgres://u:p@h/db?a=1&b=2"
"#,
        );

        let hook = compose_shell_hook(&config);

        assert!(hook.contains("export DATABASE_URL=\"postgres://u:p@h/db?a=1&b=2\""));
    }

    #[test]
    fn keeps_dollar_expansion_working_in_envvar_value() {
        let config = config_from_yaml(
            r#"
devShell:
  package:
    stable:
      - name: bash
  env:
    envvar:
      - name: PATH
        value: $PWD/bin:$PATH
"#,
        );

        let hook = compose_shell_hook(&config);

        assert!(hook.contains("export PATH=\"$PWD/bin:$PATH\""));
    }

    #[test]
    fn escapes_double_quote_backslash_and_backtick_in_envvar_value() {
        let escaped = escape_envvar_value(r#"a"b\c`d"#);

        assert_eq!(escaped, r#"a\"b\\c\`d"#);
    }

    #[test]
    fn gates_test_block_behind_test_mode() {
        let config = config_from_yaml(
            r#"
devShell:
  package:
    stable:
      - name: bash
  test:
    - pytest
"#,
        );

        let hook = compose_shell_hook(&config);

        assert!(hook.contains("if [ \"$LAZYNIX_TEST_MODE\" = \"1\" ]"));
        assert!(hook.contains("pytest"));
    }

    #[test]
    fn escapes_each_single_quote_independently() {
        let escaped = escape_for_nix_indented_string("echo ''");

        assert_eq!(escaped, concat!("echo ", r"''\'", r"''\'"));
    }

    #[test]
    fn escapes_dollar_brace_to_prevent_antiquotation() {
        let escaped = escape_for_nix_indented_string("echo ${HOME}");

        assert_eq!(escaped, concat!("echo ", r"''\$", "{HOME}"));
    }

    #[test]
    fn leaves_bare_dollar_sign_untouched() {
        let escaped = escape_for_nix_indented_string("echo $PWD $(pwd) $((1 + 1))");

        assert_eq!(escaped, "echo $PWD $(pwd) $((1 + 1))");
    }

    #[test]
    fn escapes_an_odd_number_of_quotes_before_a_dollar_sign() {
        // SEE: pairing `''` into `'''` cannot represent an odd quote
        // run before `$`; confirmed broken via `nix eval` otherwise.
        let escaped = escape_for_nix_indented_string("echo '${HOME}");

        assert_eq!(escaped, concat!("echo ", r"''\'", r"''\$", "{HOME}"));
    }

    #[test]
    fn let_binding_escapes_user_hook_referencing_home() {
        let config = config_from_yaml(
            r#"
devShell:
  package:
    stable:
      - name: bash
  shellHook:
    - "echo ${HOME}"
"#,
        );

        let binding = render_shared_shell_hook_let_binding(&config);

        assert!(binding.contains(concat!("echo ", r"''\$", "{HOME}")));
        assert!(!binding.contains("echo ${HOME}"));
    }

    #[test]
    fn let_binding_escapes_user_hook_ending_indented_string_early() {
        let config = config_from_yaml(
            r#"
devShell:
  package:
    stable:
      - name: bash
  shellHook:
    - "echo ''"
"#,
        );

        let binding = render_shared_shell_hook_let_binding(&config);

        assert!(binding.contains(concat!("echo ", r"''\'", r"''\'")));
    }

    #[test]
    fn let_binding_escapes_odd_quote_run_before_dollar_brace() {
        let config = config_from_yaml(
            r#"
devShell:
  package:
    stable:
      - name: bash
  shellHook:
    - "echo '${HOME}"
"#,
        );

        let binding = render_shared_shell_hook_let_binding(&config);

        assert!(binding.contains(concat!("echo ", r"''\'", r"''\$", "{HOME}")));
    }

    #[test]
    fn required_dotenv_entry_sources_unconditionally() {
        let config = config_from_yaml(
            r#"
devShell:
  package:
    stable:
      - name: bash
  env:
    dotenv:
      - .env
"#,
        );

        let hook = compose_shell_hook(&config);

        assert!(hook.contains("# Load dotenv file: .env"));
        assert!(!hook.contains("if [ -f"));
        assert!(hook.contains("source \""));
    }

    #[test]
    fn optional_dotenv_entry_is_guarded_by_file_existence_check() {
        let config = config_from_yaml(
            r#"
devShell:
  package:
    stable:
      - name: bash
  env:
    dotenv:
      - .env
      - path: .env.local
        optional: true
"#,
        );

        let hook = compose_shell_hook(&config);

        assert!(hook.contains("# Load dotenv file: .env\n"));
        assert!(hook.contains("# Load dotenv file (optional): .env.local"));
        let guard_pos = hook.find("if [ -f").unwrap();
        let source_pos = hook.rfind("source \"").unwrap();
        let closing_fi_pos = hook.rfind("\n            fi").unwrap();
        assert!(guard_pos < source_pos);
        assert!(source_pos < closing_fi_pos);
    }
}
