//! Subprocess-backed [`GitWorkingTree`] (`git add --intent-to-add`).

use std::path::{Path, PathBuf};
use std::process::Command;

use lnix_domain::{GitTrackOutcome, GitWorkingTree};

use crate::paths::WorkspacePaths;
use crate::process::run_capture;

/// Runs `git` anchored to [`WorkspacePaths`] with captured output via
/// [`run_capture`]. Every query collapses failures (missing `git`,
/// non-zero exit) to a conservative "no" rather than propagating an
/// error, since this adapter must never fail the caller's command.
pub struct SubprocessGitWorkingTree {
    paths: WorkspacePaths,
}

impl SubprocessGitWorkingTree {
    pub fn new(paths: WorkspacePaths) -> Self {
        Self { paths }
    }

    fn git(&self) -> Command {
        let mut command = Command::new("git");
        command.current_dir(self.paths.config_dir());
        command
    }

    fn is_inside_work_tree(&self) -> bool {
        let mut command = self.git();
        command.arg("rev-parse").arg("--is-inside-work-tree");
        run_capture(command)
            .is_ok_and(|captured| captured.success && captured.stdout.trim() == "true")
    }

    fn is_tracked(&self, path: &Path) -> bool {
        let mut command = self.git();
        command.arg("ls-files").arg("--error-unmatch").arg(path);
        run_capture(command).is_ok_and(|captured| captured.success)
    }
}

impl GitWorkingTree for SubprocessGitWorkingTree {
    fn track_generated_flake(&self) -> GitTrackOutcome {
        if !self.is_inside_work_tree() {
            return GitTrackOutcome::Skipped;
        }

        let candidates: [PathBuf; 2] = [self.paths.flake_file(), self.paths.lock_file()];
        let untracked: Vec<PathBuf> = candidates
            .into_iter()
            .filter(|path| path.exists() && !self.is_tracked(path))
            .collect();
        if untracked.is_empty() {
            return GitTrackOutcome::Skipped;
        }

        let mut command = self.git();
        command.arg("add").arg("--intent-to-add");
        for path in &untracked {
            command.arg(path);
        }
        match run_capture(command) {
            Ok(captured) if captured.success => GitTrackOutcome::Tracked(
                untracked
                    .iter()
                    .map(|path| {
                        path.file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string())
                    })
                    .collect(),
            ),
            _ => GitTrackOutcome::Skipped,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command as StdCommand;
    use tempfile::TempDir;

    fn init_repo() -> TempDir {
        let dir = TempDir::new().unwrap();
        StdCommand::new("git")
            .arg("init")
            .arg("--quiet")
            .current_dir(dir.path())
            .status()
            .unwrap();
        dir
    }

    #[test]
    fn skips_outside_a_git_work_tree() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("flake.nix"), "{}").unwrap();
        let gateway = SubprocessGitWorkingTree::new(WorkspacePaths::new(dir.path()));

        assert_eq!(gateway.track_generated_flake(), GitTrackOutcome::Skipped);
    }

    #[test]
    fn skips_when_neither_generated_file_exists() {
        let dir = init_repo();
        let gateway = SubprocessGitWorkingTree::new(WorkspacePaths::new(dir.path()));

        assert_eq!(gateway.track_generated_flake(), GitTrackOutcome::Skipped);
    }

    #[test]
    fn tracks_untracked_flake_nix_inside_a_work_tree() {
        let dir = init_repo();
        fs::write(dir.path().join("flake.nix"), "{}").unwrap();
        let gateway = SubprocessGitWorkingTree::new(WorkspacePaths::new(dir.path()));

        let outcome = gateway.track_generated_flake();

        assert_eq!(
            outcome,
            GitTrackOutcome::Tracked(vec!["flake.nix".to_string()])
        );
    }

    #[test]
    fn tracks_both_generated_files_when_present() {
        let dir = init_repo();
        fs::write(dir.path().join("flake.nix"), "{}").unwrap();
        fs::write(dir.path().join("flake.lock"), "{}").unwrap();
        let gateway = SubprocessGitWorkingTree::new(WorkspacePaths::new(dir.path()));

        let outcome = gateway.track_generated_flake();

        assert_eq!(
            outcome,
            GitTrackOutcome::Tracked(vec!["flake.nix".to_string(), "flake.lock".to_string()])
        );
    }

    #[test]
    fn skips_when_flake_nix_is_already_tracked() {
        let dir = init_repo();
        fs::write(dir.path().join("flake.nix"), "{}").unwrap();
        StdCommand::new("git")
            .arg("add")
            .arg("flake.nix")
            .current_dir(dir.path())
            .status()
            .unwrap();
        let gateway = SubprocessGitWorkingTree::new(WorkspacePaths::new(dir.path()));

        assert_eq!(gateway.track_generated_flake(), GitTrackOutcome::Skipped);
    }

    #[test]
    fn is_idempotent_once_intent_to_add_has_run() {
        let dir = init_repo();
        fs::write(dir.path().join("flake.nix"), "{}").unwrap();
        let gateway = SubprocessGitWorkingTree::new(WorkspacePaths::new(dir.path()));
        gateway.track_generated_flake();

        assert_eq!(gateway.track_generated_flake(), GitTrackOutcome::Skipped);
    }
}
