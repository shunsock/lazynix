//! Recording mocks shared by every use-case test.
//!
//! `Mocks` owns one mock per port and lends them out as a [`Deps`], so
//! a test is: build `Mocks`, run the use-case, assert on recordings.
//! No filesystem, no subprocess, no terminal.

use std::{cell::RefCell, collections::HashMap};

use lnix_domain::interface::gateway::{
    DockerContainerRunner, EvalOutcome, GitTrackOutcome, GitWorkingTree, NixEvaluator, NixRunner,
    ResolvedVersion, VersionResolver,
};
use lnix_domain::interface::persistence::{
    ConfigRepository, EnvFilePresenceChecker, FlakeReader, FlakeWriter, PinnedResolution,
    PinnedResolutions, ProjectScaffolder,
};
use lnix_domain::{
    ConfigError, DevShellDefinition, Diagnostic, DockerContainerConfig, DockerExecutionError,
    DockerImageReference, FlakeError, NixError, PackageName, PackageVersion,
    ResolvedDockerRuntimeOptions, Settings,
};

use crate::deps::Deps;
use crate::event::UseCaseEvent;
use crate::reporter::ReporterPort;

// One shared fixture so a schema change is edited here once, not in every
// test that needs a docker-only config with pinned, test and task entries.
pub(crate) const DOCKER_ONLY_WITH_SIDE_EFFECT_TARGETS: &str = r#"devShell:
  runtime:
    docker: {}
  package:
    stable: []
    pinned:
      - name: go
        version: "1.21.13"
  test:
    - cargo test
  task:
    greet:
      commands:
        - echo hi
"#;

pub(crate) fn config_from_yaml(yaml: &str) -> DevShellDefinition {
    serde_yaml::from_str(yaml).unwrap()
}

pub(crate) struct MockRepo {
    config: Option<DevShellDefinition>,
    unparseable: bool,
}

impl ConfigRepository for MockRepo {
    fn read_config(&self) -> Result<DevShellDefinition, ConfigError> {
        if self.unparseable {
            return Err(ConfigError::Parse("broken yaml".to_string()));
        }
        self.config
            .clone()
            .ok_or_else(|| ConfigError::NotFound(".".to_string()))
    }

    fn read_settings(&self) -> Result<Option<Settings>, ConfigError> {
        Ok(None)
    }
}

#[derive(Default)]
pub(crate) struct SpyWriter {
    written: RefCell<Option<String>>,
}

impl FlakeWriter for SpyWriter {
    fn write_flake(&self, contents: &str) -> Result<(), FlakeError> {
        *self.written.borrow_mut() = Some(contents.to_string());
        Ok(())
    }
}

impl SpyWriter {
    pub(crate) fn written(&self) -> Option<String> {
        self.written.borrow().clone()
    }
}

/// Records calls and returns a configurable [`GitTrackOutcome`].
/// Defaults to [`GitTrackOutcome::Skipped`], matching the common case
/// of a workspace outside a Git work tree.
#[derive(Default)]
pub(crate) struct SpyGitWorkingTree {
    outcome: GitTrackOutcome,
    calls: RefCell<u32>,
}

impl GitWorkingTree for SpyGitWorkingTree {
    fn track_generated_flake(&self) -> GitTrackOutcome {
        *self.calls.borrow_mut() += 1;
        self.outcome.clone()
    }
}

impl SpyGitWorkingTree {
    pub(crate) fn calls(&self) -> u32 {
        *self.calls.borrow()
    }
}

pub(crate) struct StubEnvChecker {
    all_present: bool,
}

impl EnvFilePresenceChecker for StubEnvChecker {
    fn exists(&self, _path: &str) -> bool {
        self.all_present
    }
}

#[derive(Default)]
pub(crate) struct MockScaffolder {
    pub(crate) config_present: bool,
    pub(crate) flake_present: bool,
    config_written: RefCell<bool>,
    flake_written: RefCell<bool>,
}

impl ProjectScaffolder for MockScaffolder {
    fn config_exists(&self) -> bool {
        self.config_present
    }

    fn flake_exists(&self) -> bool {
        self.flake_present
    }

    fn config_path_display(&self) -> String {
        "./lazynix.yaml".to_string()
    }

    fn flake_path_display(&self) -> String {
        "./flake.nix".to_string()
    }

    fn write_config_template(&self) -> Result<(), ConfigError> {
        *self.config_written.borrow_mut() = true;
        Ok(())
    }

    fn write_flake_template(&self) -> Result<(), FlakeError> {
        *self.flake_written.borrow_mut() = true;
        Ok(())
    }
}

impl MockScaffolder {
    pub(crate) fn config_written(&self) -> bool {
        *self.config_written.borrow()
    }

    pub(crate) fn flake_written(&self) -> bool {
        *self.flake_written.borrow()
    }
}

#[derive(Default)]
pub(crate) struct FakeNix {
    develop_calls: RefCell<u32>,
    flake_update_calls: RefCell<u32>,
    test_calls: RefCell<u32>,
    run_task_commands: RefCell<Option<Vec<String>>>,
    develop_command_args: RefCell<Option<Vec<String>>>,
}

impl NixRunner for FakeNix {
    fn develop(&self) -> Result<(), NixError> {
        *self.develop_calls.borrow_mut() += 1;
        Ok(())
    }

    fn develop_command(&self, args: &[String]) -> Result<i32, NixError> {
        *self.develop_command_args.borrow_mut() = Some(args.to_vec());
        Ok(0)
    }

    fn test(&self) -> Result<i32, NixError> {
        *self.test_calls.borrow_mut() += 1;
        Ok(0)
    }

    fn run_task(&self, commands: &[String]) -> Result<i32, NixError> {
        *self.run_task_commands.borrow_mut() = Some(commands.to_vec());
        Ok(0)
    }

    fn flake_update(&self) -> Result<(), NixError> {
        *self.flake_update_calls.borrow_mut() += 1;
        Ok(())
    }
}

impl FakeNix {
    pub(crate) fn develop_calls(&self) -> u32 {
        *self.develop_calls.borrow()
    }

    pub(crate) fn flake_update_calls(&self) -> u32 {
        *self.flake_update_calls.borrow()
    }

    pub(crate) fn test_calls(&self) -> u32 {
        *self.test_calls.borrow()
    }

    pub(crate) fn run_task_commands(&self) -> Option<Vec<String>> {
        self.run_task_commands.borrow().clone()
    }

    pub(crate) fn develop_command_args(&self) -> Option<Vec<String>> {
        self.develop_command_args.borrow().clone()
    }
}

#[derive(Default)]
pub(crate) struct FakeDockerContainerRunner {
    prepare_calls: RefCell<u32>,
    enter_shell_calls: RefCell<u32>,
    test_suite_calls: RefCell<u32>,
    last_docker_config: RefCell<Option<DockerContainerConfig>>,
    executed_command_args: RefCell<Option<Vec<String>>>,
    executed_task_commands: RefCell<Option<Vec<String>>>,
    fail_prepare_missing_cli: bool,
    fail_resolve_missing_bind_source: bool,
    resolve_diagnostics: Vec<Diagnostic>,
    configured_exit_code: i32,
}

impl DockerContainerRunner for FakeDockerContainerRunner {
    fn resolve_runtime_options(
        &self,
        _docker_config: &DockerContainerConfig,
    ) -> Result<ResolvedDockerRuntimeOptions, DockerExecutionError> {
        if self.fail_resolve_missing_bind_source {
            return Err(DockerExecutionError::BindMountSourceNotFound {
                host_source: "./missing".to_string(),
                resolved_path: "/repo/missing".to_string(),
            });
        }
        Ok(ResolvedDockerRuntimeOptions {
            diagnostics: self.resolve_diagnostics.clone(),
            ..ResolvedDockerRuntimeOptions::default()
        })
    }

    fn prepare_dev_shell_image(&self) -> Result<DockerImageReference, DockerExecutionError> {
        *self.prepare_calls.borrow_mut() += 1;
        if self.fail_prepare_missing_cli {
            return Err(DockerExecutionError::DockerCliNotFound);
        }
        Ok("lazynix-docker-devshell:0123456789abcdfghijklmnpqrsvwxyz"
            .parse()
            .unwrap())
    }

    fn enter_interactive_shell(
        &self,
        _image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        _resolved_options: &ResolvedDockerRuntimeOptions,
    ) -> Result<(), DockerExecutionError> {
        *self.enter_shell_calls.borrow_mut() += 1;
        *self.last_docker_config.borrow_mut() = Some(docker_config.clone());
        if self.configured_exit_code == 0 {
            Ok(())
        } else {
            Err(DockerExecutionError::ContainerNonZeroExit(
                self.configured_exit_code,
            ))
        }
    }

    fn execute_command(
        &self,
        _image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        _resolved_options: &ResolvedDockerRuntimeOptions,
        command_args: &[String],
    ) -> Result<i32, DockerExecutionError> {
        *self.last_docker_config.borrow_mut() = Some(docker_config.clone());
        *self.executed_command_args.borrow_mut() = Some(command_args.to_vec());
        Ok(self.configured_exit_code)
    }

    fn execute_test_suite(
        &self,
        _image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        _resolved_options: &ResolvedDockerRuntimeOptions,
    ) -> Result<i32, DockerExecutionError> {
        *self.test_suite_calls.borrow_mut() += 1;
        *self.last_docker_config.borrow_mut() = Some(docker_config.clone());
        Ok(self.configured_exit_code)
    }

    fn execute_sequential_task(
        &self,
        _image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        _resolved_options: &ResolvedDockerRuntimeOptions,
        task_commands: &[String],
    ) -> Result<i32, DockerExecutionError> {
        *self.last_docker_config.borrow_mut() = Some(docker_config.clone());
        *self.executed_task_commands.borrow_mut() = Some(task_commands.to_vec());
        Ok(self.configured_exit_code)
    }
}

impl FakeDockerContainerRunner {
    pub(crate) fn prepare_calls(&self) -> u32 {
        *self.prepare_calls.borrow()
    }

    pub(crate) fn enter_shell_calls(&self) -> u32 {
        *self.enter_shell_calls.borrow()
    }

    pub(crate) fn test_suite_calls(&self) -> u32 {
        *self.test_suite_calls.borrow()
    }

    pub(crate) fn last_docker_config(&self) -> Option<DockerContainerConfig> {
        self.last_docker_config.borrow().clone()
    }

    pub(crate) fn executed_command_args(&self) -> Option<Vec<String>> {
        self.executed_command_args.borrow().clone()
    }

    pub(crate) fn executed_task_commands(&self) -> Option<Vec<String>> {
        self.executed_task_commands.borrow().clone()
    }
}

#[derive(Default)]
pub(crate) struct StubEvaluator {
    failing: Vec<String>,
    /// Packages that simulate an unfree-license denial unless
    /// `allow_unfree` is passed as `true`.
    unfree: Vec<String>,
    allow_unfree_calls: RefCell<Vec<bool>>,
}

impl StubEvaluator {
    pub(crate) fn allow_unfree_calls(&self) -> Vec<bool> {
        self.allow_unfree_calls.borrow().clone()
    }
}

impl NixEvaluator for StubEvaluator {
    fn eval_package(
        &self,
        package: &PackageName,
        _arch: Option<&str>,
        allow_unfree: bool,
    ) -> Result<EvalOutcome, NixError> {
        self.allow_unfree_calls.borrow_mut().push(allow_unfree);
        if self.failing.iter().any(|name| name == package.as_str()) {
            return Ok(EvalOutcome {
                success: false,
                stderr: format!(
                    "error: attribute '{}' does not provide attribute 'outPath'",
                    package
                ),
            });
        }
        if !allow_unfree && self.unfree.iter().any(|name| name == package.as_str()) {
            return Ok(EvalOutcome {
                success: false,
                stderr: format!(
                    "error: Refusing to evaluate package '{}' since it has an unfree license",
                    package
                ),
            });
        }
        Ok(EvalOutcome {
            success: true,
            stderr: String::new(),
        })
    }
}

#[derive(Default)]
pub(crate) struct StubResolver {
    failing: Vec<(String, String)>,
    resolve_calls: RefCell<Vec<String>>,
    infra_failure: bool,
}

impl VersionResolver for StubResolver {
    fn resolve(
        &self,
        name: &PackageName,
        version: &PackageVersion,
    ) -> Result<ResolvedVersion, NixError> {
        self.resolve_calls.borrow_mut().push(name.to_string());
        if self.infra_failure {
            return Err(NixError::NoExitCode);
        }
        if let Some((_, message)) = self.failing.iter().find(|(n, _)| n == name.as_str()) {
            return Err(NixError::VersionResolution {
                spec: format!("{}@{}", name, version),
                message: message.clone(),
            });
        }
        Ok(ResolvedVersion {
            commit: "e607cb51abf1dac19bf39d6ff8c07c8c37e81e0e".parse().unwrap(),
            attr: "go_1_21".to_string(),
        })
    }

    fn search(
        &self,
        _name: &PackageName,
        _version_constraint: Option<&str>,
        _json: bool,
        _one: bool,
    ) -> Result<String, NixError> {
        Ok("go 1.21.13 nixpkgs/e607cb5#go_1_21".to_string())
    }
}

impl StubResolver {
    pub(crate) fn resolve_calls(&self) -> Vec<String> {
        self.resolve_calls.borrow().clone()
    }
}

#[derive(Default)]
pub(crate) struct MockFlakeReader {
    inputs: PinnedResolutions,
    raw: Option<String>,
    read_calls: RefCell<u32>,
    pinned_keys_calls: RefCell<Vec<Vec<(PackageName, PackageVersion)>>>,
    should_fail: bool,
}

impl FlakeReader for MockFlakeReader {
    fn read_pinned_inputs(
        &self,
        pinned_keys: &[(PackageName, PackageVersion)],
    ) -> Result<PinnedResolutions, FlakeError> {
        *self.read_calls.borrow_mut() += 1;
        self.pinned_keys_calls
            .borrow_mut()
            .push(pinned_keys.to_vec());
        if self.should_fail {
            return Err(FlakeError::Read(std::io::Error::other(
                "mock flake reader failure",
            )));
        }
        Ok(self.inputs.clone())
    }

    fn read_raw(&self) -> Result<Option<String>, FlakeError> {
        if self.should_fail {
            return Err(FlakeError::Read(std::io::Error::other(
                "mock flake reader failure",
            )));
        }
        Ok(self.raw.clone())
    }
}

impl MockFlakeReader {
    pub(crate) fn new(inputs: PinnedResolutions) -> Self {
        Self {
            inputs,
            ..Self::default()
        }
    }

    pub(crate) fn empty() -> Self {
        Self::default()
    }

    /// Sets the raw `flake.nix` contents `read_raw` should return.
    pub(crate) fn with_raw(mut self, raw: impl Into<String>) -> Self {
        self.raw = Some(raw.into());
        self
    }

    pub(crate) fn read_calls(&self) -> u32 {
        *self.read_calls.borrow()
    }

    /// Records the `pinned_keys` slice supplied on each
    /// `read_pinned_inputs` call, in call order.
    pub(crate) fn pinned_keys_calls(&self) -> Vec<Vec<(PackageName, PackageVersion)>> {
        self.pinned_keys_calls.borrow().clone()
    }
}

#[derive(Default)]
pub(crate) struct RecordingReporter {
    events: RefCell<Vec<UseCaseEvent>>,
}

impl ReporterPort for RecordingReporter {
    fn report(&self, event: &UseCaseEvent) {
        self.events.borrow_mut().push(event.clone());
    }
}

impl RecordingReporter {
    pub(crate) fn events(&self) -> Vec<UseCaseEvent> {
        self.events.borrow().clone()
    }
}

/// One mock per port, lent out as a [`Deps`].
pub(crate) struct Mocks {
    pub(crate) repo: MockRepo,
    pub(crate) flake_writer: SpyWriter,
    pub(crate) git_working_tree: SpyGitWorkingTree,
    pub(crate) flake_reader: MockFlakeReader,
    pub(crate) env: StubEnvChecker,
    pub(crate) scaffolder: MockScaffolder,
    pub(crate) nix: FakeNix,
    pub(crate) docker_container_runner: FakeDockerContainerRunner,
    pub(crate) nix_eval: StubEvaluator,
    pub(crate) resolver: StubResolver,
    pub(crate) reporter: RecordingReporter,
}

impl Mocks {
    pub(crate) fn with_config(config: DevShellDefinition) -> Self {
        Self::build(Some(config))
    }

    pub(crate) fn with_missing_config() -> Self {
        Self::build(None)
    }

    pub(crate) fn with_unparseable_config() -> Self {
        let mut mocks = Self::build(None);
        mocks.repo.unparseable = true;
        mocks
    }

    pub(crate) fn with_missing_env_files(mut self) -> Self {
        self.env = StubEnvChecker { all_present: false };
        self
    }

    pub(crate) fn with_existing_scaffold(mut self, config: bool, flake: bool) -> Self {
        self.scaffolder.config_present = config;
        self.scaffolder.flake_present = flake;
        self
    }

    pub(crate) fn with_failing_packages(mut self, names: &[&str]) -> Self {
        self.nix_eval.failing = names.iter().map(|name| name.to_string()).collect();
        self
    }

    pub(crate) fn with_unfree_packages(mut self, names: &[&str]) -> Self {
        self.nix_eval.unfree = names.iter().map(|name| name.to_string()).collect();
        self
    }

    pub(crate) fn with_failing_versions(mut self, entries: &[(&str, &str)]) -> Self {
        self.resolver.failing = entries
            .iter()
            .map(|(name, message)| (name.to_string(), message.to_string()))
            .collect();
        self
    }

    pub(crate) fn with_resolver_infra_failure(mut self) -> Self {
        self.resolver.infra_failure = true;
        self
    }

    pub(crate) fn with_flake_reader(mut self, reader: MockFlakeReader) -> Self {
        self.flake_reader = reader;
        self
    }

    pub(crate) fn with_git_track_outcome(mut self, outcome: GitTrackOutcome) -> Self {
        self.git_working_tree = SpyGitWorkingTree {
            outcome,
            ..SpyGitWorkingTree::default()
        };
        self
    }

    pub(crate) fn with_failing_flake_reader(mut self) -> Self {
        self.flake_reader = MockFlakeReader {
            should_fail: true,
            ..MockFlakeReader::default()
        };
        self
    }

    pub(crate) fn with_failing_docker_prepare(mut self) -> Self {
        self.docker_container_runner.fail_prepare_missing_cli = true;
        self
    }

    pub(crate) fn with_failing_docker_resolve_options(mut self) -> Self {
        self.docker_container_runner
            .fail_resolve_missing_bind_source = true;
        self
    }

    pub(crate) fn with_docker_resolve_diagnostics(mut self, diagnostics: Vec<Diagnostic>) -> Self {
        self.docker_container_runner.resolve_diagnostics = diagnostics;
        self
    }

    pub(crate) fn with_docker_exit_code(mut self, exit_code: i32) -> Self {
        self.docker_container_runner.configured_exit_code = exit_code;
        self
    }

    fn build(config: Option<DevShellDefinition>) -> Self {
        Self {
            repo: MockRepo {
                config,
                unparseable: false,
            },
            flake_writer: SpyWriter::default(),
            git_working_tree: SpyGitWorkingTree::default(),
            flake_reader: MockFlakeReader::empty(),
            env: StubEnvChecker { all_present: true },
            scaffolder: MockScaffolder::default(),
            nix: FakeNix::default(),
            docker_container_runner: FakeDockerContainerRunner::default(),
            nix_eval: StubEvaluator::default(),
            resolver: StubResolver::default(),
            reporter: RecordingReporter::default(),
        }
    }

    /// Asserts that nothing observable happened: no flake write, no lock
    /// update, no pinned resolution, and no nix or docker execution.
    pub(crate) fn assert_nothing_happened(&self) {
        assert!(self.flake_writer.written().is_none(), "flake.nix written");
        assert_eq!(self.nix.flake_update_calls(), 0, "flake.lock updated");
        assert!(self.resolver.resolve_calls().is_empty(), "pinned resolved");
        assert_eq!(self.nix.develop_calls(), 0);
        assert_eq!(self.nix.test_calls(), 0);
        assert!(self.nix.run_task_commands().is_none());
        assert!(self.nix.develop_command_args().is_none());
        assert_eq!(self.docker_container_runner.prepare_calls(), 0);
        assert_eq!(self.docker_container_runner.enter_shell_calls(), 0);
        assert_eq!(self.docker_container_runner.test_suite_calls(), 0);
        assert!(
            self.docker_container_runner
                .executed_command_args()
                .is_none()
        );
        assert!(
            self.docker_container_runner
                .executed_task_commands()
                .is_none()
        );
    }

    pub(crate) fn deps(&self) -> Deps<'_> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_flake_reader_returns_configured_inputs() {
        let mut inputs: PinnedResolutions = HashMap::new();
        inputs.insert(
            ("go".parse().unwrap(), "1.21.13".parse().unwrap()),
            PinnedResolution {
                commit: "5ed62751abf1dac19bf39d6ff8c07c8c37e81e0e".parse().unwrap(),
                attr: "go_1_21".into(),
            },
        );
        let reader = MockFlakeReader::new(inputs.clone());

        assert_eq!(reader.read_pinned_inputs(&[]).unwrap(), inputs);
    }

    #[test]
    fn mock_flake_reader_records_read_calls() {
        let reader = MockFlakeReader::empty();

        let _ = reader.read_pinned_inputs(&[]);
        let _ = reader.read_pinned_inputs(&[]);

        assert_eq!(reader.read_calls(), 2);
    }

    #[test]
    fn mocks_with_config_defaults_flake_reader_to_empty() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        ));

        assert!(m.flake_reader.read_pinned_inputs(&[]).unwrap().is_empty());
    }
}
