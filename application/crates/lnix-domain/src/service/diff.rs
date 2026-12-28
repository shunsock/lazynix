//! Line-oriented diff summary for "is this in sync" checks (`lnix
//! generate --check`).

/// Maximum number of differing lines shown by [`summarize_line_diff`];
/// a long mismatch is truncated so a CI log stays readable.
const MAX_SHOWN_LINES: usize = 10;

/// Summarizes how `actual` differs from `expected`, line by line.
///
/// This is intentionally not a full diff algorithm: it compares line
/// `i` of `actual` against line `i` of `expected` and reports the
/// first mismatches, with no alignment and no move/insert detection.
/// An inserted or deleted line therefore shows as a run of
/// line-number mismatches rather than a single change, but that is
/// an acceptable trade-off for a check that only needs to say
/// "flake.nix is out of date, here is roughly where" without taking
/// on a diff algorithm dependency.
///
/// Returns an empty string when `expected` and `actual` are equal
/// line-for-line.
pub fn summarize_line_diff(expected: &str, actual: &str) -> String {
    let expected_lines: Vec<&str> = expected.lines().collect();
    let actual_lines: Vec<&str> = actual.lines().collect();
    let line_count = expected_lines.len().max(actual_lines.len());

    let mismatches: Vec<(usize, Option<&str>, Option<&str>)> = (0..line_count)
        .filter_map(|i| {
            let expected_line = expected_lines.get(i).copied();
            let actual_line = actual_lines.get(i).copied();
            (expected_line != actual_line).then_some((i + 1, expected_line, actual_line))
        })
        .collect();

    let mut rendered: Vec<String> = mismatches
        .iter()
        .take(MAX_SHOWN_LINES)
        .map(|(line_no, expected_line, actual_line)| {
            render_mismatch(*line_no, *expected_line, *actual_line)
        })
        .collect();

    if mismatches.len() > MAX_SHOWN_LINES {
        rendered.push(format!(
            "  ... and {} more differing line(s)",
            mismatches.len() - MAX_SHOWN_LINES
        ));
    }

    rendered.join("\n")
}

fn render_mismatch(
    line_no: usize,
    expected_line: Option<&str>,
    actual_line: Option<&str>,
) -> String {
    match (expected_line, actual_line) {
        (Some(expected_line), Some(actual_line)) => {
            format!("  line {line_no}:\n    expected: {expected_line}\n    actual:   {actual_line}")
        }
        (Some(expected_line), None) => {
            format!("  line {line_no}: missing (expected: {expected_line})")
        }
        (None, Some(actual_line)) => {
            format!("  line {line_no}: unexpected (found: {actual_line})")
        }
        (None, None) => unreachable!("mismatch requires at least one side to be present"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_text_has_no_diff() {
        let text = "a\nb\nc\n";

        assert_eq!(summarize_line_diff(text, text), "");
    }

    #[test]
    fn reports_a_single_changed_line_with_its_number() {
        let expected = "a\nb\nc\n";
        let actual = "a\nX\nc\n";

        let diff = summarize_line_diff(expected, actual);

        assert!(diff.contains("line 2:"));
        assert!(diff.contains("expected: b"));
        assert!(diff.contains("actual:   X"));
    }

    #[test]
    fn reports_a_line_missing_from_actual() {
        let expected = "a\nb\n";
        let actual = "a\n";

        let diff = summarize_line_diff(expected, actual);

        assert!(diff.contains("line 2: missing (expected: b)"));
    }

    #[test]
    fn reports_an_unexpected_extra_line_in_actual() {
        let expected = "a\n";
        let actual = "a\nb\n";

        let diff = summarize_line_diff(expected, actual);

        assert!(diff.contains("line 2: unexpected (found: b)"));
    }

    #[test]
    fn truncates_after_the_configured_maximum_and_counts_the_rest() {
        let expected: String = (0..15).map(|i| format!("line{i}\n")).collect();
        let actual: String = (0..15).map(|i| format!("X{i}\n")).collect();

        let diff = summarize_line_diff(&expected, &actual);

        assert_eq!(diff.matches("line ").count(), MAX_SHOWN_LINES);
        assert!(diff.contains("... and 5 more differing line(s)"));
    }
}
