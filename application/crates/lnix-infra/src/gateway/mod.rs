//! Subprocess adapters for the domain's gateway ports.

mod devbox;
mod docker_container_runner;
mod git_working_tree;
mod nix_evaluator;
mod nix_runner;
mod version_resolver;

pub use docker_container_runner::SubprocessDockerContainerRunner;
pub use git_working_tree::SubprocessGitWorkingTree;
pub use nix_evaluator::SubprocessNixEvaluator;
pub use nix_runner::SubprocessNixRunner;
pub use version_resolver::NixVersionsResolver;
