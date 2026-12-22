//! Port for building, loading, and running isolated Docker DevShell containers.

use crate::definition::DockerContainerConfig;
use crate::error::DockerExecutionError;
use crate::service::docker_runtime::ResolvedDockerRuntimeOptions;
use crate::values::DockerImageReference;

/// Builds the `.#docker` Nix derivation, ensures the resulting image is
/// loaded into the local Docker daemon, and runs commands inside an
/// isolated container mounted to the project workspace.
pub trait DockerContainerRunner {
    /// Resolves host-dependent Docker runtime options (`docker.user: host`,
    /// `docker.passEnv`, and `docker.volumes` bind paths) before building
    /// or launching the container.
    ///
    /// Non-fatal findings (missing `passEnv` variables, absent `optional`
    /// bind mount sources) are returned inside
    /// [`ResolvedDockerRuntimeOptions::diagnostics`] so the application
    /// layer can surface them through the reporter port.
    fn resolve_runtime_options(
        &self,
        docker_config: &DockerContainerConfig,
    ) -> Result<ResolvedDockerRuntimeOptions, DockerExecutionError>;

    /// Builds `.#docker` via Nix and loads the tarball into Docker when
    /// not already present in the local image cache.
    fn prepare_dev_shell_image(&self) -> Result<DockerImageReference, DockerExecutionError>;

    /// Enters an interactive shell inside the isolated container.
    fn enter_interactive_shell(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        resolved_options: &ResolvedDockerRuntimeOptions,
    ) -> Result<(), DockerExecutionError>;

    /// Executes `command_args` inside the isolated container, returning
    /// the container process's exit code.
    fn execute_command(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        resolved_options: &ResolvedDockerRuntimeOptions,
        command_args: &[String],
    ) -> Result<i32, DockerExecutionError>;

    /// Executes the declared test suite (`LAZYNIX_TEST_MODE=1`) inside
    /// the isolated container, returning the exit code.
    fn execute_test_suite(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        resolved_options: &ResolvedDockerRuntimeOptions,
    ) -> Result<i32, DockerExecutionError>;

    /// Executes `task_commands` sequentially (joined with `&&`) inside
    /// the isolated container, returning the exit code.
    fn execute_sequential_task(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        resolved_options: &ResolvedDockerRuntimeOptions,
        task_commands: &[String],
    ) -> Result<i32, DockerExecutionError>;
}
