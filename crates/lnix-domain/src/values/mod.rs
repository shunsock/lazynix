//! Value objects shared across the workspace.
//!
//! Each type wraps a `String` (or enum) and enforces its invariant in
//! `TryFrom<String>`. Serde integration (`try_from` / `into`) ensures
//! that deserialized values are always valid.

mod commit_sha;
mod docker_image_reference;
mod docker_network_mode;
mod docker_port_mapping;
mod docker_target_arch;
mod docker_target_os;
mod docker_workdir_path;
mod env_var_name;
mod package_name;
mod package_version;
mod registry_url;
mod task_name;

pub use commit_sha::CommitSha;
pub use docker_image_reference::DockerImageReference;
pub use docker_network_mode::{DEFAULT_DOCKER_NETWORK_MODE, DockerNetworkMode};
pub use docker_port_mapping::DockerPortMapping;
pub use docker_target_arch::DockerTargetArch;
pub use docker_target_os::DockerTargetOs;
pub use docker_workdir_path::{DEFAULT_DOCKER_WORKDIR_PATH, DockerWorkdirPath};
pub use env_var_name::EnvVarName;
pub use package_name::PackageName;
pub use package_version::PackageVersion;
pub use registry_url::RegistryUrl;
pub use task_name::TaskName;
