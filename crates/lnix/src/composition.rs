//! Composition root: constructs concrete adapters and lends them to
//! use-cases as [`Deps`].
//!
//! This is the only place that knows both the ports and their
//! implementations; use-cases see `&dyn` ports only.

use std::path::Path;

use lnix_app::Deps;
use lnix_infra::WorkspacePaths;
use lnix_infra::gateway::{
    NixVersionsResolver, SubprocessDockerContainerRunner, SubprocessGitWorkingTree,
    SubprocessNixEvaluator, SubprocessNixRunner,
};
use lnix_infra::persistence::{
    FsConfigRepository, FsEnvFileChecker, FsFlakeReader, FsFlakeWriter, FsProjectScaffolder,
};

use crate::presenter::TerminalPresenter;

/// Owns one adapter per port for the duration of a command.
pub struct AdapterSet {
    repo: FsConfigRepository,
    flake_writer: FsFlakeWriter,
    git_working_tree: SubprocessGitWorkingTree,
    flake_reader: FsFlakeReader,
    env: FsEnvFileChecker,
    scaffolder: FsProjectScaffolder,
    nix: SubprocessNixRunner,
    docker_container_runner: SubprocessDockerContainerRunner,
    nix_eval: SubprocessNixEvaluator,
    resolver: NixVersionsResolver,
    reporter: TerminalPresenter,
}

impl AdapterSet {
    pub fn new(config_dir: &Path) -> Self {
        let paths = WorkspacePaths::new(config_dir);
        Self {
            repo: FsConfigRepository::new(paths.clone()),
            flake_writer: FsFlakeWriter::new(paths.clone()),
            git_working_tree: SubprocessGitWorkingTree::new(paths.clone()),
            flake_reader: FsFlakeReader::new(paths.clone()),
            env: FsEnvFileChecker::new(paths.clone()),
            scaffolder: FsProjectScaffolder::new(paths.clone()),
            nix: SubprocessNixRunner::new(paths.clone()),
            docker_container_runner: SubprocessDockerContainerRunner::new(paths),
            nix_eval: SubprocessNixEvaluator,
            resolver: NixVersionsResolver,
            reporter: TerminalPresenter,
        }
    }

    pub fn deps(&self) -> Deps<'_> {
        Deps {
            repo: &self.repo,
            flake_writer: &self.flake_writer,
            git_working_tree: &self.git_working_tree,
            flake_reader: &self.flake_reader,
            env: &self.env,
            scaffolder: &self.scaffolder,
            nix: &self.nix,
            docker_container_runner: &self.docker_container_runner,
            nix_eval: &self.nix_eval,
            resolver: &self.resolver,
            reporter: &self.reporter,
        }
    }
}
