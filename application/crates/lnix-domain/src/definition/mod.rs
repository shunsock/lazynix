//! Configuration AST mirroring the structure of `lazynix.yaml`.
//!
//! Field-level invariants (package names, task names, ...) are enforced
//! by the value objects in [`crate::values`] during deserialization.
//! Cross-field constraints are checked by [`validate_config`].

mod dev_shell;
mod docker;
mod env;
mod package;
mod raw_runtime;
mod runtime;
mod settings;
mod task;
mod validate;

pub use dev_shell::{DevShell, DevShellDefinition};
pub use docker::{
    DevShellRuntime, DevShellRuntimeOverride, DockerContainerConfig, DockerVolumeMount,
};
pub use env::{DotenvEntry, Env, EnvVar};
pub use package::{Package, PackageEntry, PinnedPackageEntry};
pub use runtime::{DeclaredRuntimes, SelectedRuntime};
pub use settings::Settings;
pub use task::TaskDef;
pub use validate::{
    diagnose_docker_discarded_port_mappings, diagnose_docker_hidden_paths,
    diagnose_docker_host_bind_mounts, diagnose_docker_unmounted_host_paths, validate_config,
};
