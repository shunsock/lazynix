//! Renders the bash test-runner block embedded in the shell hook.
//!
//! The block runs each declared test command, tallies pass/fail counts,
//! and exits non-zero if any command failed. It is gated behind
//! `LAZYNIX_TEST_MODE` by the caller.

/// Quotes `cmd` as a single bash word, using the standard
/// single-quote-doubling idiom (`'` -> `'\''`) so the `for` loop below
/// sees each test command as exactly one word regardless of embedded
/// spaces, double quotes, or `$`.
///
/// Wrapping in single quotes (instead of double quotes) also keeps
/// `$` from expanding here, in the outer `shellHook` context; it is
/// deliberately expanded once, inside the nested `bash -c "$test_cmd"`
/// below, which is the only place a test command's own `$VAR` should
/// be resolved.
fn shell_single_quote(cmd: &str) -> String {
    format!("'{}'", cmd.replace('\'', r"'\''"))
}

/// Renders the test-runner script for the given commands.
///
/// Returns an empty string when no tests are declared, so the caller
/// can skip emitting the `LAZYNIX_TEST_MODE` guard entirely.
pub(super) fn render_test_execution(tests: &[String]) -> String {
    if tests.is_empty() {
        return String::new();
    }

    let test_commands = tests
        .iter()
        .map(|cmd| format!("        {}", shell_single_quote(cmd)))
        .collect::<Vec<_>>()
        .join(" \\\n");

    format!(
        r#"TESTS_FAILED=0
TESTS_PASSED=0

echo "Running tests..."
echo "================="

for test_cmd in \
{}
do
    echo ""
    echo "Running: $test_cmd"
    echo "---"
    if bash -c "$test_cmd"; then
        TESTS_PASSED=$((TESTS_PASSED + 1))
        echo "[PASS] $test_cmd"
    else
        TESTS_FAILED=$((TESTS_FAILED + 1))
        echo "[FAIL] $test_cmd"
    fi
done

echo ""
echo "================="
echo "Test Results: $TESTS_PASSED passed, $TESTS_FAILED failed"

if [ $TESTS_FAILED -gt 0 ]; then
    exit 1
fi"#,
        test_commands
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_empty_when_no_tests() {
        let tests: Vec<String> = vec![];

        let script = render_test_execution(&tests);

        assert_eq!(script, "");
    }

    #[test]
    fn renders_loop_over_each_command() {
        let tests = vec!["pytest".to_string(), "cargo test".to_string()];

        let script = render_test_execution(&tests);

        assert!(script.contains("pytest"));
        assert!(script.contains("cargo test"));
        assert!(script.contains("for test_cmd in"));
        assert!(script.contains("Test Results:"));
        assert!(script.contains("exit 1"));
    }

    #[test]
    fn single_quotes_a_command_containing_embedded_double_quotes() {
        let tests = vec![r#"test -n "a b""#.to_string()];

        let script = render_test_execution(&tests);

        assert!(script.contains(r#"'test -n "a b"'"#));
    }

    #[test]
    fn escapes_an_embedded_single_quote_in_a_command() {
        let escaped = shell_single_quote("it's a test");

        assert_eq!(escaped, r"'it'\''s a test'");
    }

    #[test]
    fn leaves_dollar_sign_unexpanded_in_the_for_loop_list() {
        // SEE: `$test_cmd` must expand only once, inside the nested
        // `bash -c "$test_cmd"`, never while building the `for` list.
        let tests = vec!["test \"$CI\" = true".to_string()];

        let script = render_test_execution(&tests);

        assert!(script.contains(r#"'test "$CI" = true'"#));
    }
}
