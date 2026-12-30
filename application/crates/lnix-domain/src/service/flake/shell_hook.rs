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

/// Bash that re-exposes the aliases from the configured `shellAlias`
/// files as executables under `$PWD/.lazynix/aliases/bin`, prepended to
/// `$PATH`. `nix develop -c CMD` execs argv directly and zsh/fish do not
/// inherit bash aliases, but all of them resolve `$PATH` files.
/// `{FILE_LIST}` is replaced with the quoted, resolved alias file paths.
///
/// Design constraints (each one fixes a failure reproduced under bash):
/// - The shebang is the absolute `$BASH` of the generating shell, never
///   `#!/usr/bin/env bash`: `env` searches `$PATH`, whose head is the
///   wrapper directory, so an alias named `bash` (or `sh`, `env`) would
///   exec itself forever, and `lnix test` runs `bash -c true`.
/// - Each wrapper strips only its own directory from the live `$PATH`, so
///   `alias ls='ls --color=auto'` does not re-exec itself, while later
///   `$PATH` additions (direnv, venv) stay visible. The wrapper derives
///   its directory at run time with `cd -P`/`pwd -P` and compares it to
///   each `$PATH` element resolved the same way; a spelling baked in at
///   generation time diverges under symlinks or other mount paths and
///   recursed again. The strip splits `$PATH` on `:` and compares whole
///   elements; never use `${PATH//pattern/repl}` because the `/` in the
///   absolute path collides with the substitution delimiters and
///   corrupts the whole `$PATH`.
/// - Definitions are re-read with `grep` from the configured files, never
///   from `alias -p`: that lists every alias in the session (including
///   unrelated `~/.bashrc` ones, which concurrent sessions then deleted
///   from each other), and a multi-line value shifted its lines so the
///   tail was `eval`ed as a command (`alias nl=$'a\n;touch PWNED;#'`).
///   The `grep` pattern only matches one physical line.
/// - Names must match `[A-Za-z_][A-Za-z0-9_+-]*`. `.`/`..` made the final
///   `mv` write outside the directory, and dot-prefixed names were never
///   listed by the cleanup glob. Rejected names still work in interactive
///   bash through the per-file `eval`.
/// - Temp files come from `mktemp` in `.tmp/` below the wrapper directory,
///   so neither an alias name like `a.tmp.b` nor a PID collision across
///   containers can clash with a wrapper or another session.
/// - When the directory is not writable (read-only mount) the whole block
///   is skipped silently, like a missing alias file, and `$PATH` is left
///   alone.
/// - The directory is never wiped (`rm -rf` + `mkdir`): concurrent
///   `nix develop` sessions would see it briefly empty. Each wrapper is
///   moved into place with `mv -f`, and cleanup removes only regular
///   files carrying the `# lazynix-alias-wrapper` marker for aliases no
///   longer defined, so foreign files are never deleted.
/// - Values are unquoted via `eval`, which matches bash's own alias
///   semantics. Embedding the quoted form would make the whole value one
///   command word.
///
/// Known limitation: a value with an unbalanced quote fails with
/// `unexpected EOF`, exactly like native bash alias expansion.
const ALIAS_PATH_WRAPPERS: &str = r##"# Expose shell aliases as $PATH executables
lazynix_alias_bin_dir="$PWD/.lazynix/aliases/bin"
mkdir -p "$lazynix_alias_bin_dir" 2>/dev/null
if [ -w "$lazynix_alias_bin_dir" ]; then
    lazynix_alias_tmp_dir="$lazynix_alias_bin_dir/.tmp"
    mkdir -p "$lazynix_alias_tmp_dir" 2>/dev/null
    lazynix_alias_names_seen=""
    for lazynix_alias_file in {FILE_LIST}; do
        [ -f "$lazynix_alias_file" ] || continue
        while IFS= read -r lazynix_alias_def; do
            [ -z "$lazynix_alias_def" ] && continue
            lazynix_alias_def=${lazynix_alias_def#"${lazynix_alias_def%%[![:space:]]*}"}
            lazynix_alias_name=${lazynix_alias_def#alias }
            lazynix_alias_name=${lazynix_alias_name%%=*}
            case "$lazynix_alias_name" in
                [A-Za-z_]*) ;;
                *) continue ;;
            esac
            case "$lazynix_alias_name" in
                *[!A-Za-z0-9_+-]*) continue ;;
            esac
            eval "lazynix_alias_value=${lazynix_alias_def#*=}" 2>/dev/null || continue
            lazynix_alias_tmp=$(mktemp "$lazynix_alias_tmp_dir/${lazynix_alias_name}.XXXXXX") || continue
            {
                printf '#!%s\n' "$BASH"
                printf '%s\n' '# lazynix-alias-wrapper'
                printf '%s\n' 'lazynix_alias_self_bin_dir=$(cd -P -- "$(dirname -- "${BASH_SOURCE[0]}")" 2>/dev/null && pwd -P)'
                printf '%s\n' 'lazynix_alias_rebuilt_path=""'
                printf '%s\n' 'IFS=: read -r -a lazynix_alias_path_parts <<< "$PATH"'
                printf '%s\n' 'for lazynix_alias_path_part in "${lazynix_alias_path_parts[@]}"; do'
                printf '%s\n' '    lazynix_alias_path_part_real=$(cd -P -- "$lazynix_alias_path_part" 2>/dev/null && pwd -P)'
                printf '%s\n' '    [ "$lazynix_alias_path_part_real" = "$lazynix_alias_self_bin_dir" ] && continue'
                printf '%s\n' '    lazynix_alias_rebuilt_path="${lazynix_alias_rebuilt_path:+$lazynix_alias_rebuilt_path:}$lazynix_alias_path_part"'
                printf '%s\n' 'done'
                printf '%s\n' 'PATH="$lazynix_alias_rebuilt_path"'
                printf '%s "$@"\n' "$lazynix_alias_value"
            } > "$lazynix_alias_tmp" 2>/dev/null
            chmod +x "$lazynix_alias_tmp" 2>/dev/null
            mv -f "$lazynix_alias_tmp" "$lazynix_alias_bin_dir/$lazynix_alias_name" 2>/dev/null
            lazynix_alias_names_seen="$lazynix_alias_names_seen $lazynix_alias_name"
        done < <(grep -E '^[[:space:]]*alias ' "$lazynix_alias_file" 2>/dev/null)
    done
    shopt -s nullglob dotglob
    for lazynix_alias_existing in "$lazynix_alias_bin_dir"/*; do
        [ -f "$lazynix_alias_existing" ] || continue
        lazynix_alias_existing_name=$(basename "$lazynix_alias_existing")
        case " $lazynix_alias_names_seen " in
            *" $lazynix_alias_existing_name "*) continue ;;
        esac
        grep -qx '# lazynix-alias-wrapper' "$lazynix_alias_existing" 2>/dev/null && rm -f "$lazynix_alias_existing"
    done
    shopt -u nullglob dotglob
    export PATH="$lazynix_alias_bin_dir:$PATH"
fi"##;

fn render_shell_alias_loading(alias_files: &[String]) -> String {
    if alias_files.is_empty() {
        return String::new();
    }
    let per_file_loading = alias_files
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
        .join("\n\n");
    let file_list = alias_files
        .iter()
        .map(|file| format!("\"{}\"", resolve_path(file)))
        .collect::<Vec<_>>()
        .join(" ");
    let wrappers = ALIAS_PATH_WRAPPERS.replace("{FILE_LIST}", &file_list);
    format!(
        "{per_file_loading}\n\n{}",
        indent(&wrappers, "            ")
    )
}

fn render_user_hook(shell_hook: &[String]) -> String {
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

    fn config_with_aliases(files: &[&str]) -> DevShellDefinition {
        let items = files
            .iter()
            .map(|f| format!("    - \"{f}\"\n"))
            .collect::<String>();
        config_from_yaml(&format!(
            "devShell:\n  runtime:\n    nix: {{}}\n  package:\n    stable:\n      - name: bash\n  shellAlias:\n{items}"
        ))
    }

    #[test]
    fn omits_path_wrappers_when_shell_alias_is_empty() {
        let config = config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        );

        let hook = compose_shell_hook(&config);

        assert!(!hook.contains("lazynix_alias_bin_dir"));
        assert!(!hook.contains(".lazynix"));
    }

    #[test]
    fn alias_wrappers_live_under_project_lazynix_directory() {
        let hook = compose_shell_hook(&config_with_aliases(&["./a.sh"]));

        assert!(hook.contains(r#"lazynix_alias_bin_dir="$PWD/.lazynix/aliases/bin""#));
    }

    #[test]
    fn alias_wrapper_directory_is_never_wiped() {
        let hook = compose_shell_hook(&config_with_aliases(&["./a.sh"]));

        assert!(hook.contains(r#"mkdir -p "$lazynix_alias_bin_dir""#));
        assert!(!hook.contains("rm -rf"));
    }

    #[test]
    fn reads_alias_definitions_from_configured_files_only() {
        let hook = compose_shell_hook(&config_with_aliases(&["./a.sh", "~/.b.sh"]));

        assert!(!hook.contains("alias -p"));
        assert!(hook.contains(r#"for lazynix_alias_file in "$PWD/a.sh" "$HOME/.b.sh"; do"#));
    }

    #[test]
    fn alias_value_is_unquoted_via_eval() {
        let hook = compose_shell_hook(&config_with_aliases(&["./a.sh"]));

        assert!(hook.contains(r#"eval "lazynix_alias_value=${lazynix_alias_def#*=}""#));
    }

    #[test]
    fn alias_wrappers_replace_atomically_without_path_pattern_substitution() {
        let hook = compose_shell_hook(&config_with_aliases(&["./a.sh"]));

        assert!(hook.contains(r#"mv -f "$lazynix_alias_tmp""#));
        assert!(!hook.contains("${PATH//"));
    }

    #[test]
    fn alias_wrapper_directory_is_prepended_to_path() {
        let hook = compose_shell_hook(&config_with_aliases(&["./a.sh"]));

        assert!(hook.contains(r#"export PATH="$lazynix_alias_bin_dir:$PATH""#));
    }

    #[test]
    fn alias_wrapper_block_is_emitted_once_for_multiple_files() {
        let hook = compose_shell_hook(&config_with_aliases(&["./a.sh", "~/.b.sh"]));

        assert_eq!(hook.matches("lazynix_alias_bin_dir=").count(), 1);
    }

    #[test]
    fn keeps_per_file_eval_loading_alongside_path_wrappers() {
        let hook = compose_shell_hook(&config_with_aliases(&["./a.sh", "~/.b.sh"]));

        assert_eq!(
            hook.matches(r#"eval "$(grep -E '^[[:space:]]*alias '"#)
                .count(),
            2
        );
        let grep_pos = hook.rfind(r#"eval "$(grep -E"#).unwrap();
        let wrapper_pos = hook.find("lazynix_alias_bin_dir=").unwrap();
        assert!(grep_pos < wrapper_pos);
    }

    #[test]
    fn let_binding_escapes_dollar_brace_in_alias_wrapper_block() {
        let binding = render_shared_shell_hook_let_binding(&config_with_aliases(&["./a.sh"]));

        assert!(binding.contains(concat!(
            r"''\$",
            r"{lazynix_alias_rebuilt_path:+$lazynix_alias_rebuilt_path:}$lazynix_alias_path_part"
        )));
        assert_eq!(
            binding.matches("${").count(),
            binding.matches(r"''\${").count()
        );
    }

    #[test]
    fn renders_nothing_when_shell_hook_is_omitted_or_empty() {
        let omitted = config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        );
        let empty = config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n  shellHook: []\n",
        );

        assert_eq!(compose_shell_hook(&omitted), "");
        assert_eq!(compose_shell_hook(&empty), "");
    }

    #[test]
    fn orders_dotenv_then_envvar_then_alias_then_user_hook() {
        let config = config_from_yaml(
            r#"
devShell:
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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
  runtime:
    nix: {}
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

    /// Runs `compose_shell_hook` for `alias_file_body` under real bash in
    /// a fresh project directory, followed by `commands`. Kills the
    /// process after 10 seconds so a recursion regression fails instead
    /// of hanging the suite.
    struct HookRun {
        project_dir: std::path::PathBuf,
        stdout: String,
        succeeded: bool,
    }

    fn run_hook_in_bash(test_name: &str, alias_file_body: &str, commands: &str) -> HookRun {
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        let project_dir = std::env::temp_dir().join(format!(
            "lnix-shell-hook-{}-{test_name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&project_dir);
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::write(project_dir.join("aliases.sh"), alias_file_body).unwrap();
        let script = format!(
            "{}\n{commands}\n",
            compose_shell_hook(&config_with_aliases(&["./aliases.sh"]))
        );
        std::fs::write(project_dir.join("hook.sh"), script).unwrap();

        let mut child = Command::new("bash")
            .arg("hook.sh")
            .current_dir(&project_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() > deadline {
                child.kill().unwrap();
                panic!("hook script did not finish within 10 seconds");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let output = child.wait_with_output().unwrap();
        HookRun {
            project_dir,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            succeeded: output.status.success(),
        }
    }

    #[test]
    fn runs_wrapper_with_extra_arguments() {
        let run = run_hook_in_bash(
            "extra-args",
            "alias myalias='echo hello from myalias'\n",
            "myalias arg1 arg2",
        );

        assert!(run.succeeded);
        assert_eq!(run.stdout, "hello from myalias arg1 arg2\n");
    }

    #[test]
    fn wraps_indented_alias_lines() {
        let run = run_hook_in_bash(
            "indented",
            "if true; then\n  alias indented='echo indented ok'\nfi\n\talias tabbed='echo tabbed ok'\n",
            "indented && tabbed",
        );

        assert!(run.succeeded);
        assert_eq!(run.stdout, "indented ok\ntabbed ok\n");
    }

    #[test]
    fn terminates_when_alias_shadows_its_own_command() {
        let run = run_hook_in_bash(
            "self-shadow",
            "alias ls='ls --color=auto'\n",
            "ls / > /dev/null && echo done",
        );

        assert!(run.succeeded);
        assert_eq!(run.stdout, "done\n");
    }

    #[test]
    fn terminates_when_alias_is_named_after_its_interpreter() {
        let run = run_hook_in_bash(
            "named-bash",
            "alias bash='echo wrapped bash'\n",
            "bash -c true",
        );

        assert!(run.succeeded);
        assert_eq!(run.stdout, "wrapped bash -c true\n");
    }

    #[test]
    fn skips_wrapper_for_alias_name_outside_allowlist() {
        let run = run_hook_in_bash(
            "bad-names",
            "alias ..='cd ..'\nalias .hidden='echo h'\nalias 1st='echo 1'\nalias ok='echo ok'\n",
            "find .lazynix/aliases/bin -type f | sort",
        );

        assert!(run.succeeded);
        assert_eq!(run.stdout, ".lazynix/aliases/bin/ok\n");
        assert!(!run.project_dir.join(".lazynix/aliases/bin/..").is_file());
    }

    #[test]
    fn removes_only_stale_wrappers_it_generated() {
        let run = run_hook_in_bash(
            "stale-cleanup",
            "alias keep='echo keep'\n",
            "if [ -z \"$RERUN\" ]; then\n\
             export RERUN=1\n\
             printf '#!/bin/sh\\n# lazynix-alias-wrapper\\n' > .lazynix/aliases/bin/stale\n\
             printf 'unrelated\\n' > .lazynix/aliases/bin/foreign\n\
             exec bash hook.sh\n\
             fi\n\
             ls .lazynix/aliases/bin",
        );

        assert!(run.succeeded);
        assert_eq!(run.stdout, "foreign\nkeep\n");
    }
}
