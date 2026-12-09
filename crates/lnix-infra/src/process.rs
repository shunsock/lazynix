//! Shared subprocess execution for the gateway adapters.
//!
//! Two execution shapes exist across all gateways, so stdio wiring lives
//! in one place:
//!
//! - [`run_inherit`] / [`run_inherit_status`] — interactive commands;
//!   the child owns the terminal and only the exit status comes back.
//! - [`run_capture`] / [`Captured::from_output`] — capturing commands;
//!   stdout/stderr come back for the caller to interpret.

use std::io;
use std::process::{Command, ExitStatus, Output, Stdio};
use std::string::FromUtf8Error;

use lnix_domain::NixError;

/// Captured output of a completed subprocess.
#[derive(Debug)]
pub(crate) struct Captured {
    pub success: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Low-level inherited-stdio runner returning the raw [`ExitStatus`].
pub(crate) fn run_inherit_status(mut command: Command) -> io::Result<ExitStatus> {
    command
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
}

impl Captured {
    /// Decodes a finished [`Output`] as UTF-8. Callers own the mapping
    /// of spawn failures, so this only covers the post-spawn step.
    pub(crate) fn from_output(output: Output) -> Result<Self, FromUtf8Error> {
        Ok(Self {
            success: output.status.success(),
            exit_code: output.status.code(),
            stdout: String::from_utf8(output.stdout)?,
            stderr: String::from_utf8(output.stderr)?,
        })
    }
}

/// Runs `command` with inherited stdio and returns its exit code as a
/// [`NixError`] result.
pub(crate) fn run_inherit(command: Command) -> Result<i32, NixError> {
    let status = run_inherit_status(command)?;
    status.code().ok_or(NixError::NoExitCode)
}

/// Runs `command` capturing stdout/stderr as UTF-8 for `nix` gateways.
///
/// A non-zero exit is NOT an error here: capturing callers (eval,
/// version resolution) interpret failure output themselves.
pub(crate) fn run_capture(mut command: Command) -> Result<Captured, NixError> {
    let output = command.output()?;
    Ok(Captured::from_output(output)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherit_returns_exit_code_of_failing_command() {
        let mut command = Command::new("sh");
        command.arg("-c").arg("exit 3");

        let code = run_inherit(command).unwrap();

        assert_eq!(code, 3);
    }

    #[test]
    fn capture_collects_stdout_and_stderr() {
        let mut command = Command::new("sh");
        command.arg("-c").arg("echo out; echo err 1>&2");

        let captured = run_capture(command).unwrap();

        assert!(captured.success);
        assert_eq!(captured.exit_code, Some(0));
        assert_eq!(captured.stdout, "out\n");
        assert_eq!(captured.stderr, "err\n");
    }

    #[test]
    fn capture_reports_failure_without_erroring() {
        let mut command = Command::new("sh");
        command.arg("-c").arg("echo boom 1>&2; exit 1");

        let captured = run_capture(command).unwrap();

        assert!(!captured.success);
        assert_eq!(captured.exit_code, Some(1));
        assert_eq!(captured.stderr, "boom\n");
    }

    #[test]
    fn spawn_failure_maps_to_nix_error() {
        let command = Command::new("definitely-not-a-real-binary-xyz");

        let result = run_capture(command);

        assert!(matches!(result, Err(NixError::Spawn(_))));
    }
}
