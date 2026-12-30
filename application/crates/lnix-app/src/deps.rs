//! The dependency bundle every use-case receives.
//!
//! One context struct (rather than per-use-case structs or generic
//! type parameters) keeps use-case signatures flat as ports are added,
//! and lets the composition root wire adapters exactly once. `&dyn`
//! dispatch is negligible for a CLI, and swapping mocks in tests is a
//! plain struct literal.

use crate::reporter::ReporterPort;
use lnix_domain::interface::gateway::{
    DockerContainerRunner, GitWorkingTree, NixEvaluator, NixRunner, VersionResolver,
};
use lnix_domain::interface::persistence::{
    ConfigRepository, EnvFilePresenceChecker, FlakeReader, FlakeWriter, ProjectScaffolder,
};

/// Borrowed bundle of every port a use-case may touch.
///
/// The composition root (the binary) owns the adapter values; `Deps`
/// only borrows them for the duration of one command.
pub struct Deps<'a> {
    /// Reads `lazynix.yaml` and `lazynix-settings.yaml`.
    pub repo: &'a dyn ConfigRepository,
    /// Persists rendered `flake.nix` content.
    pub flake_writer: &'a dyn FlakeWriter,
    /// Registers a newly written `flake.nix`/`flake.lock` with Git so
    /// Nix can read them inside a fresh work tree.
    pub git_working_tree: &'a dyn GitWorkingTree,
    /// Recovers pinned `(commit, attr)` from the existing `flake.nix`.
    pub flake_reader: &'a dyn FlakeReader,
    /// Checks dotenv files referenced by the config exist.
    pub env: &'a dyn EnvFilePresenceChecker,
    /// Writes the bundled starter files for `lnix init`.
    pub scaffolder: &'a dyn ProjectScaffolder,
    /// Runs interactive `nix` commands (develop/test/task/update).
    pub nix: &'a dyn NixRunner,
    /// Builds/loads `.#docker` and runs commands in isolated Docker containers.
    pub docker_container_runner: &'a dyn DockerContainerRunner,
    /// Evaluates package availability via `nix eval` (capturing).
    pub nix_eval: &'a dyn NixEvaluator,
    /// Resolves/searches package versions via nix-versions (capturing).
    pub resolver: &'a dyn VersionResolver,
    /// Emits semantic events to the presentation adapter.
    pub reporter: &'a dyn ReporterPort,
}

#[cfg(test)]
mod tests {
    use crate::mocks::*;

    #[test]
    fn bundles_all_ports_and_dispatches_through_dyn() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        ));
        let deps = m.deps();

        let config = deps.repo.read_config().unwrap();
        let write_result = deps.flake_writer.write_flake("{}");
        let pinned = deps.flake_reader.read_pinned_inputs(&[]).unwrap();
        let env_exists = deps.env.exists(".env");
        let exit_code = deps.nix.develop_command(&["true".to_string()]).unwrap();
        let outcome = deps
            .nix_eval
            .eval_package(&"bash".parse().unwrap(), None, true)
            .unwrap();
        let resolved = deps
            .resolver
            .resolve(&"go".parse().unwrap(), &"1.21.13".parse().unwrap())
            .unwrap();

        assert_eq!(config.dev_shell.package.stable[0].name.as_str(), "bash");
        assert!(write_result.is_ok());
        assert!(pinned.is_empty());
        assert!(env_exists);
        assert_eq!(exit_code, 0);
        assert!(outcome.success);
        assert_eq!(resolved.attr, "go_1_21");
    }
}
