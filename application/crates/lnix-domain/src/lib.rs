//! Domain layer of LazyNix: the innermost crate of the workspace.
//!
//! It defines:
//!
//! - Value objects ([`PackageName`], [`TaskName`], [`DockerTargetArch`], ...)
//!   that validate their invariants at construction time, so that illegal
//!   values are unrepresentable everywhere downstream.
//! - The configuration AST ([`DevShellDefinition`] and friends) that mirrors the
//!   structure of `lazynix.yaml`.
//! - Pure domain services ([`service`]): flake rendering, Docker runtime
//!   plan construction & error classification, lint classification and
//!   reporting, task-command interpolation.
//! - Ports ([`interface`]): the traits infrastructure adapters
//!   implement, together with the focused error types they return.
//!
//! This crate performs no I/O and depends only on `serde` / `thiserror`.

mod definition;
mod error;
mod values;

pub mod interface;
pub mod service;

pub use definition::{
    DeclaredRuntimes, DevShell, DevShellDefinition, DevShellRuntime, DevShellRuntimeOverride,
    DockerContainerConfig, DockerVolumeMount, DotenvEntry, Env, EnvVar, Package, PackageEntry,
    PinnedPackageEntry, SelectedRuntime, Settings, TaskDef,
    diagnose_docker_discarded_port_mappings, diagnose_docker_hidden_paths,
    diagnose_docker_host_bind_mounts, diagnose_docker_unmounted_host_paths, validate_config,
};
pub use error::{
    ConfigError, Diagnostic, DockerExecutionError, DockerImageBuildFailureDetail, FlakeError,
    NixError, ParseError, RuntimeSelectionError, ValidationError,
};
pub use interface::gateway::{DockerContainerRunner, GitTrackOutcome, GitWorkingTree};
pub use interface::persistence::{FlakeReader, FlakeWriter};
pub use service::diff::summarize_line_diff;
pub use service::docker_runtime::{
    BuiltNixDockerArchive, DOCKER_DEVSHELL_DEFAULT_TAG, DOCKER_DEVSHELL_IMAGE_NAME,
    DOCKER_FLAKE_PACKAGE_INSTALLABLE, DOCKER_NON_ROOT_HOME_DIR, DockerContainerCommandMode,
    DockerRunInvocationPlan, ResolvedDockerHiddenPath, ResolvedDockerRuntimeOptions,
    ResolvedDockerUser, ResolvedDockerVolumeMount, build_docker_run_arguments,
    classify_docker_daemon_failure, classify_docker_image_build_failure,
    classify_docker_info_failure, parse_nix_docker_build_output,
    resolve_loaded_docker_image_reference,
};
pub use service::flake::render_flake;
pub use service::lint::{
    PackageValidationError, ValidationResult, classify_nix_eval_error, format_validation_result,
    format_validation_result_verbose,
};
pub use service::task::{TaskSummary, cli_args_would_be_dropped, interpolate_command, list_tasks};
pub use values::{
    CommitSha, DockerBindSourcePath, DockerContainerUser, DockerHiddenPath, DockerImageReference,
    DockerNetworkMode, DockerPortMapping, DockerTargetArch, DockerTargetOs, DockerVolumeName,
    DockerVolumeTargetPath, DockerWorkdirPath, EnvVarName, PackageName, PackageVersion,
    RegistryUrl, TaskName,
};
