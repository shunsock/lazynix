//! Gateway ports for external processes.
//!
//! Execution shapes are kept as separate traits because their semantics
//! differ: [`NixRunner`] and [`DockerContainerRunner`] drive interactive
//! dev-shell sessions with inherited stdio, while [`NixEvaluator`] and
//! [`VersionResolver`] capture output for the domain to interpret.

mod docker_container_runner;
mod git_working_tree;
mod nix_evaluator;
mod nix_runner;
mod version_resolver;

pub use docker_container_runner::DockerContainerRunner;
pub use git_working_tree::{GitTrackOutcome, GitWorkingTree};
pub use nix_evaluator::{EvalOutcome, NixEvaluator};
pub use nix_runner::NixRunner;
pub use version_resolver::{ResolvedVersion, VersionResolver};
