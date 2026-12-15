//! Subprocess-backed [`NixEvaluator`] (capturing `nix eval`).

use std::process::Command;

use lnix_domain::interface::gateway::{EvalOutcome, NixEvaluator};
use lnix_domain::{NixError, PackageName};
use rayon::prelude::*;

use crate::process::run_capture;

/// Evaluates `nixpkgs#<package>` via `nix eval`, capturing output.
///
/// Shell-injection safety is carried by [`PackageName`], which only
/// permits alphanumerics, hyphens, underscores, and dots.
pub struct SubprocessNixEvaluator;

impl NixEvaluator for SubprocessNixEvaluator {
    fn eval_package(
        &self,
        package: &PackageName,
        arch: Option<&str>,
        allow_unfree: bool,
    ) -> Result<EvalOutcome, NixError> {
        let mut command = Command::new("nix");
        command.arg("eval");
        if allow_unfree {
            // CONSTRAINT: --impure は env var と組にしなければならない。
            // REASON: 無いと flake が unfree 許可を無視するため。
            command.arg("--impure");
            command.env("NIXPKGS_ALLOW_UNFREE", "1");
        }
        if let Some(arch) = arch {
            command.arg("--system").arg(arch);
        }
        // NOTE: a bare attribute path exits 0 without forcing the
        // license check; `.outPath` forces it.
        command.arg(format!("nixpkgs#{}.outPath", package));

        let captured = run_capture(command)?;
        Ok(EvalOutcome {
            success: captured.success,
            stderr: captured.stderr,
        })
    }

    /// Parallel override: each `nix eval` is a slow independent
    /// subprocess, so rayon fans them out while the port keeps its
    /// sequential-looking contract.
    fn eval_packages(
        &self,
        packages: &[PackageName],
        arch: Option<&str>,
        allow_unfree: bool,
    ) -> Result<Vec<EvalOutcome>, NixError> {
        packages
            .par_iter()
            .map(|package| self.eval_package(package, arch, allow_unfree))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eval_succeeds_for_existing_package() {
        let package: PackageName = "hello".parse().unwrap();

        let outcome = SubprocessNixEvaluator
            .eval_package(&package, None, true)
            .unwrap();

        assert!(outcome.success, "stderr: {}", outcome.stderr);
    }

    #[test]
    fn eval_fails_for_nonexistent_package() {
        let package: PackageName = "nonexistent-pkg-xyz-12345".parse().unwrap();

        let outcome = SubprocessNixEvaluator
            .eval_package(&package, None, true)
            .unwrap();

        assert!(!outcome.success);
        assert!(outcome.stderr.contains("does not provide"));
    }

    #[test]
    fn eval_for_explicit_arch_completes() {
        let package: PackageName = "hello".parse().unwrap();

        let outcome = SubprocessNixEvaluator
            .eval_package(&package, Some("x86_64-linux"), true)
            .unwrap();

        assert!(outcome.success || !outcome.stderr.is_empty());
    }

    #[test]
    fn eval_denies_unfree_package_when_allow_unfree_is_false() {
        let package: PackageName = "terraform".parse().unwrap();

        let outcome = SubprocessNixEvaluator
            .eval_package(&package, None, false)
            .unwrap();

        assert!(!outcome.success, "stderr: {}", outcome.stderr);
    }

    #[test]
    fn eval_allows_unfree_package_when_allow_unfree_is_true() {
        let package: PackageName = "terraform".parse().unwrap();

        let outcome = SubprocessNixEvaluator
            .eval_package(&package, None, true)
            .unwrap();

        assert!(outcome.success, "stderr: {}", outcome.stderr);
    }
}
