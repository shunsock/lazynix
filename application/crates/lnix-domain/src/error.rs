//! Domain-owned error and diagnostic types.
//!
//! Besides parse/validation errors raised by the domain itself, this
//! module defines the focused error types returned through the ports in
//! [`crate::interface`]. Keeping them here (not in infrastructure)
//! preserves the inward-only dependency direction: adapters map their
//! concrete failures into these types.

use thiserror::Error;

/// Raised when a raw string cannot be converted into a value object.
///
/// These errors surface during YAML deserialization (via `serde(try_from)`),
/// so an invalid name never enters the system as a typed value.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    #[error(
        "Invalid package name: '{0}'. Package names should contain only alphanumeric characters, hyphens, underscores, and dots (for nested attributes like python312Packages.pip)"
    )]
    InvalidPackageName(String),

    #[error("Package version cannot be empty")]
    EmptyPackageVersion,

    #[error(
        "Invalid task name: '{0}'. Task names should contain only alphanumeric characters, hyphens, and underscores"
    )]
    InvalidTaskName(String),

    #[error(
        "Invalid environment variable name: '{0}'. Variable names must match [a-zA-Z_][a-zA-Z0-9_]*"
    )]
    InvalidEnvVarName(String),

    #[error(
        "Invalid registry URL: '{0}'. Expected format: 'github:OWNER/REPO/BRANCH' (e.g., 'github:NixOS/nixpkgs/nixos-26.05')"
    )]
    InvalidRegistryUrl(String),

    #[error(
        "Invalid commit SHA: '{0}'. Expected a full 40-character lowercase hex SHA (e.g., '5ed62751abf1dac19bf39d6ff8c07c8c37e81e0e')"
    )]
    InvalidCommitSha(String),

    #[error(
        "Invalid Docker target architecture: '{0}'. Supported architectures: 'x86_64' ('amd64'), 'aarch64' ('arm64')"
    )]
    InvalidDockerTargetArch(String),

    #[error(
        "Unsupported Docker target OS: '{0}'. Docker DevShell images currently support only 'linux'"
    )]
    UnsupportedDockerTargetOs(String),

    #[error(
        "Invalid Docker workdir path: '{0}'. Workdir must be a normalized absolute path (e.g. '/workspace'), contain only ASCII alphanumerics, '/', '_', '-', '.', and must not target '/' or reserved container directories ('/nix', '/bin', '/sbin', '/usr', '/etc', '/proc', '/sys', '/dev', '/tmp', '/root', '/var', '/lib', '/lib64', '/run')"
    )]
    InvalidDockerWorkdirPath(String),

    #[error(
        "Invalid Docker network mode: '{0}'. Network names must start with an ASCII alphanumeric character and contain only ASCII alphanumerics, '_', '.', or '-'"
    )]
    InvalidDockerNetworkMode(String),

    #[error(
        "Invalid Docker port mapping: '{0}'. Expected '[HOST_IP:]HOST_PORT:CONTAINER_PORT[/tcp|/udp]' with ports in 1..=65535"
    )]
    InvalidDockerPortMapping(String),

    #[error(
        "Invalid Docker image reference: '{0}'. Expected a non-empty image reference or ID without whitespace or a leading '-'"
    )]
    InvalidDockerImageReference(String),

    #[error(
        "Invalid Docker container user: '{0}'. Expected 'root', 'host', or numeric 'UID:GID' (e.g. '1000:1000')"
    )]
    InvalidDockerUser(String),

    #[error(
        "Invalid Docker volume name: '{0}'. Volume names must start with an ASCII alphanumeric character and contain only ASCII alphanumerics, '_', '.', or '-'"
    )]
    InvalidDockerVolumeName(String),

    #[error(
        "Invalid Docker volume target path: '{0}'. Target must be a normalized absolute path (e.g. '/home/lazynix/.cache/uv'), contain only ASCII alphanumerics, '/', '_', '-', '.', and must not target '/' or reserved system directories ('/nix', '/bin', '/sbin', '/usr', '/proc', '/sys', '/dev', '/lib', '/lib64', or '/etc' itself)"
    )]
    InvalidDockerVolumeTargetPath(String),

    #[error(
        "Invalid Docker bind mount source path: '{0}'. Source path must be non-empty, must not contain NUL or newline characters, and must not start with '$' (environment variables are not expanded; use '~/' for the home directory)"
    )]
    InvalidDockerBindSourcePath(String),

    #[error(
        "Invalid docker.hiddenPaths entry: '{0}'. Expected a file or directory inside the workspace, relative to lazynix.yaml (e.g. '.env', 'config/secrets'), without '..', '~', '$', or glob characters ('*', '?')"
    )]
    InvalidDockerHiddenPath(String),
}

/// Raised by [`crate::validate_config`] for constraints that span
/// multiple fields and therefore cannot be expressed by a single
/// value object.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    #[error("Task '{0}' has an empty commands list. At least one command must be specified")]
    EmptyTaskCommands(String),

    #[error(
        "Pinned package '{name}' has invalid version '{version}': only alphanumeric characters, '.', '_', and '-' are allowed"
    )]
    InvalidPinnedVersionCharacters { name: String, version: String },

    // CONSTRAINT: このバリアントはポインタ1語分に留めなければならない。
    // REASON: Stringを5つ内包すると result_large_err 閾値を超えるため。
    #[error(
        "Pinned packages ('{first_name}', '{first_version}') and ('{second_name}', '{second_version}') both encode to the flake input name '{encoded}'; use a distinct name or version",
        first_name = .0.first_name, first_version = .0.first_version,
        second_name = .0.second_name, second_version = .0.second_version, encoded = .0.encoded
    )]
    PinnedInputNameCollision(Box<PinnedNameCollision>),

    #[error(
        "Pinned packages ('{first_name}', '{first_version}') and ('{second_name}', '{second_version}') both encode to the flake let-binding name '{encoded}'; use a distinct name or version",
        first_name = .0.first_name, first_version = .0.first_version,
        second_name = .0.second_name, second_version = .0.second_version, encoded = .0.encoded
    )]
    PinnedBindingNameCollision(Box<PinnedNameCollision>),

    /// The same package name is declared more than once across
    /// `stable`/`unstable`/`pinned` (or twice within `pinned` under
    /// different versions). `occurrences` labels each declaration,
    /// e.g. `["stable", "pinned@1.21.13"]`.
    #[error(
        "Package '{name}' is declared more than once ({}); keep exactly one declaration so the intended version is the one on PATH",
        occurrences.join(", ")
    )]
    DuplicatePackageName {
        name: String,
        occurrences: Vec<String>,
    },

    #[error(
        "Duplicate Docker volume mount target '{0}'. Each mount in docker.volumes must target a distinct container path"
    )]
    DuplicateDockerVolumeTarget(String),

    #[error(
        "Docker volume mount target '{0}' conflicts with docker.workdir; the project workspace is already mounted at docker.workdir"
    )]
    DockerVolumeTargetConflictsWithWorkdir(String),

    #[error(
        "Environment variable '{0}' cannot be listed in docker.passEnv because LazyNix or the Docker image already sets it inside the container (reserved: HOME, PATH, SSL_CERT_FILE, NIX_SSL_CERT_FILE, LAZYNIX_TEST_MODE)"
    )]
    ReservedDockerPassEnv(String),

    #[error(
        "Docker volume mount target '{target}' lies inside '{hidden_path}', which docker.hiddenPaths hides; remove one of the two"
    )]
    DockerVolumeTargetInsideHiddenPath { target: String, hidden_path: String },
}

/// The two pinned `(name, version)` pairs that encoded to the same flake
/// identifier, plus the shared encoded value they collided on.
///
/// Boxed inside [`ValidationError`] to keep that enum's size small; see
/// the `CONSTRAINT` note on the variants that hold it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedNameCollision {
    pub first_name: String,
    pub first_version: String,
    pub second_name: String,
    pub second_version: String,
    pub encoded: String,
}

/// Non-fatal finding from [`crate::validate_config`] or runtime-specific
/// diagnostic checks.
///
/// Diagnostics are returned as values so the domain stays free of I/O;
/// the caller decides how (and whether) to display them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diagnostic {
    /// The config declares no packages at all.
    NoPackages,
    /// A dotenv entry escapes the project workspace and will not be
    /// mounted inside an isolated Docker container.
    DockerUnmountedDotenvPath(String),
    /// A shellAlias entry escapes the project workspace and will not be
    /// mounted inside an isolated Docker container.
    DockerUnmountedShellAliasPath(String),
    /// `docker.ports` is configured but `docker.network` is a mode in
    /// which Docker discards port publishing (`none` or `host`).
    DockerPortsDiscardedByNetworkMode { network: String, ports: Vec<String> },
    /// A `docker.volumes` bind mount points outside the project
    /// workspace (`/` absolute path, `~`/`~/` home reference, or `..`
    /// traversal), relaxing container isolation and introducing
    /// host-machine coupling.
    DockerBindMountOutsideWorkspace {
        source: String,
        target: String,
        readonly: bool,
    },
    /// An environment variable listed in `docker.passEnv` is not set
    /// on the host and will be skipped.
    DockerMissingPassEnv(String),
    /// An optional `docker.volumes` bind mount source does not exist on
    /// the host and will be skipped.
    DockerOptionalBindMountSkipped { source: String, target: String },
    /// A `docker.hiddenPaths` entry does not exist on the host, so
    /// nothing is hidden.
    DockerHiddenPathNotFound(String),
    /// A dotenv entry is concealed by `docker.hiddenPaths`, so its
    /// variables are not loaded inside the container.
    DockerHiddenDotenvPath(String),
    /// A shellAlias entry is concealed by `docker.hiddenPaths`, so its
    /// aliases are not loaded inside the container.
    DockerHiddenShellAliasPath(String),
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Diagnostic::NoPackages => write!(f, "No packages specified in lazynix.yaml"),
            Diagnostic::DockerUnmountedDotenvPath(path) => write!(
                f,
                "Dotenv path '{path}' points outside the project workspace and will not be mounted inside the Docker container"
            ),
            Diagnostic::DockerUnmountedShellAliasPath(path) => write!(
                f,
                "Shell alias path '{path}' points outside the project workspace and will not be mounted inside the Docker container"
            ),
            Diagnostic::DockerPortsDiscardedByNetworkMode { network, ports } => write!(
                f,
                "docker.ports ({}) has no effect because docker.network is '{network}'; Docker discards published ports in this mode",
                ports.join(", ")
            ),
            Diagnostic::DockerBindMountOutsideWorkspace {
                source,
                target,
                readonly: false,
            } => write!(
                f,
                "Docker bind mount '{source}' -> '{target}' mounts a host path outside the project workspace as read-write, relaxing container isolation and adding host-machine coupling; set 'readonly: true' if write access is not required"
            ),
            Diagnostic::DockerBindMountOutsideWorkspace {
                source,
                target,
                readonly: true,
            } => write!(
                f,
                "Docker bind mount '{source}' -> '{target}' mounts a host path outside the project workspace, relaxing container isolation and adding host-machine coupling"
            ),
            Diagnostic::DockerMissingPassEnv(name) => write!(
                f,
                "Environment variable '{name}' listed in docker.passEnv is not set on the host and will be skipped"
            ),
            Diagnostic::DockerOptionalBindMountSkipped { source, target } => write!(
                f,
                "Optional Docker bind mount source '{source}' (target '{target}') does not exist on the host and will be skipped"
            ),
            Diagnostic::DockerHiddenPathNotFound(path) => write!(
                f,
                "docker.hiddenPaths entry '{path}' does not exist on the host, so nothing is hidden; if it is created while the container is running, the container can read it"
            ),
            Diagnostic::DockerHiddenDotenvPath(path) => write!(
                f,
                "Dotenv path '{path}' is hidden by docker.hiddenPaths, so its variables will not be loaded inside the Docker container"
            ),
            Diagnostic::DockerHiddenShellAliasPath(path) => write!(
                f,
                "Shell alias path '{path}' is hidden by docker.hiddenPaths, so its aliases will not be loaded inside the Docker container"
            ),
        }
    }
}

/// Raised when a CLI flag asks for a runtime that `lazynix.yaml` did not
/// declare under `devShell.runtime`.
#[derive(Error, Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeSelectionError {
    #[error(
        "`nix` is not declared in `runtime`; add `nix: {{}}` under `runtime` to run on the host"
    )]
    NixNotDeclared,

    #[error(
        "`docker` is not declared in `runtime`; add `docker:` under `runtime` to run in a container"
    )]
    DockerNotDeclared,
}

/// Why `devShell.runtime` could not be turned into a
/// [`crate::DeclaredRuntimes`]. Surfaces through serde as a YAML parse error.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub(crate) enum RuntimeDeclarationError {
    #[error("`runtime` is missing; declare `nix: {{}}` or `docker:` under it")]
    Missing,

    #[error(
        "`runtime` declares neither `nix` nor `docker`; declare `nix: {{}}` or `docker:` under it"
    )]
    NothingDeclared,

    #[error("`default` under `runtime` is required when both `nix` and `docker` are declared")]
    DefaultRequired,

    #[error("`default` under `runtime` is `{0}`, but `{0}` is not declared under `runtime`")]
    DefaultNotDeclared(&'static str),

    #[error("`runtime: {value}` is the 0.8.0 syntax; {hint}")]
    LegacyRuntimeValue { value: String, hint: &'static str },

    #[error(
        "`docker:` directly under `devShell` is the 0.8.0 syntax; move `docker:` under `runtime:`"
    )]
    LegacyDockerSection,
}

/// Failures reading or writing the project's own configuration files,
/// raised through [`crate::interface::persistence::ConfigRepository`].
#[derive(Error, Debug)]
pub enum ConfigError {
    #[error("lazynix.yaml not found in {0}")]
    NotFound(String),

    #[error("Invalid YAML syntax: {0}")]
    Parse(String),

    #[error("Config validation failed: {0}")]
    Invalid(#[from] ValidationError),

    #[error("Failed to read or write config: {0}")]
    Io(#[from] std::io::Error),

    #[error("Dotenv file not found: {0}")]
    DotenvFileNotFound(String),
}

/// Failures persisting or reading `flake.nix` content, raised through
/// [`crate::interface::persistence::FlakeWriter`] and
/// [`crate::interface::persistence::FlakeReader`].
#[derive(Error, Debug)]
pub enum FlakeError {
    #[error("Failed to write flake.nix: {0}")]
    Write(#[from] std::io::Error),

    /// I/O error while reading `flake.nix`. `#[from]` is attached to
    /// `Write` because thiserror derives at most one `From<io::Error>`
    /// per enum, so `Read` variants must be constructed explicitly.
    #[error("Failed to read flake.nix: {0}")]
    Read(std::io::Error),
}

/// Failures executing `nix`, raised through the gateways in
/// [`crate::interface::gateway`].
#[derive(Error, Debug)]
pub enum NixError {
    #[error("Failed to execute nix command: {0}")]
    Spawn(#[from] std::io::Error),

    #[error("Nix command exited with status {0}")]
    NonZeroExit(i32),

    #[error("Nix command terminated without an exit code")]
    NoExitCode,

    #[error("Failed to convert command output to UTF-8: {0}")]
    InvalidUtf8(#[from] std::string::FromUtf8Error),

    #[error("Version resolution failed for '{spec}': {message}")]
    VersionResolution {
        /// The `name@version` spec that was being resolved.
        spec: String,
        /// Why resolution failed (stderr or parse detail).
        message: String,
    },
}

/// Captured exit status and stderr from a failed `nix build .#docker` run.
///
/// Boxed inside [`DockerExecutionError`] so the error enum stays small
/// enough to satisfy clippy's `result_large_err` threshold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockerImageBuildFailureDetail {
    pub exit_code: Option<i32>,
    pub stderr: String,
}

/// Failures building, loading, or running the Docker DevShell container,
/// raised through [`crate::interface::gateway::DockerContainerRunner`].
#[derive(Error, Debug)]
pub enum DockerExecutionError {
    #[error("flake.nix not found at '{0}'. Run 'lnix generate' or 'lnix develop' first")]
    FlakeFileNotFound(String),

    #[error(
        "Docker CLI ('docker') was not found in PATH. Install Docker Desktop, OrbStack, or docker-ce to use the Docker runtime"
    )]
    DockerCliNotFound,

    #[error(
        "Docker daemon does not appear to be running: {0}. Start Docker Desktop, OrbStack, or dockerd and try again"
    )]
    DockerDaemonNotRunning(String),

    #[error(
        "Failed to access Docker daemon: {0}. Check socket permissions (e.g. 'docker' group) and DOCKER_HOST / context configuration"
    )]
    DockerDaemonAccessFailed(String),

    #[error(
        "Building uncached Linux packages for a Docker image requires a Nix Linux builder matching the target architecture (e.g., OrbStack, Determinate Nix, or nix-darwin 'nix.linux-builder' on macOS): {0}"
    )]
    LinuxBuilderRequiredForDarwin(String),

    #[error(
        "Failed to build Docker DevShell image via 'nix build .#docker' (exit: {exit_code:?}): {stderr}",
        exit_code = .0.exit_code,
        stderr = .0.stderr
    )]
    DockerImageBuildFailed(Box<DockerImageBuildFailureDetail>),

    #[error(
        "Unexpected output from 'nix build .#docker': '{0}'. Expected a '/nix/store/<32-char-hash>-...' path"
    )]
    InvalidNixStoreOutputPath(String),

    #[error("Failed to load built Docker image tarball into Docker: {0}")]
    DockerImageLoadFailed(String),

    #[error("Failed to tag loaded Docker image for cache reuse: {0}")]
    DockerImageTagFailed(String),

    #[error("Failed to resolve project workspace directory for Docker bind mount: {0}")]
    WorkspaceResolutionFailed(std::io::Error),

    #[error(
        "Project workspace path '{0}' cannot be safely bind-mounted into Docker (must be valid UTF-8 without newline or NUL characters)"
    )]
    InvalidWorkspaceMountPath(String),

    #[error(
        "Docker bind mount source '{host_source}' (resolved to '{resolved_path}') does not exist on the host; create it or set 'optional: true'"
    )]
    BindMountSourceNotFound {
        host_source: String,
        resolved_path: String,
    },

    #[error("Failed to resolve docker.hiddenPaths entry '{hidden_path}': {detail}")]
    HiddenPathResolutionFailed { hidden_path: String, detail: String },

    #[error("Failed to resolve Docker bind mount source '{host_source}': {detail}")]
    BindMountResolutionFailed { host_source: String, detail: String },

    #[error(
        "Cannot expand '~' in Docker bind mount source '{0}' because the HOME environment variable is not set"
    )]
    HomeDirectoryNotSet(String),

    #[error(
        "docker.user: 'host' is only supported on Unix hosts; specify an explicit numeric 'UID:GID' or 'root' instead"
    )]
    HostUserResolutionUnsupported,

    #[error("Failed to execute subprocess for Docker runtime: {0}")]
    SubprocessSpawnFailed(#[from] std::io::Error),

    #[error("Docker container exited with status {0}")]
    ContainerNonZeroExit(i32),

    #[error("Docker container process terminated without an exit code")]
    ContainerExitedWithoutStatus,

    #[error("Failed to convert subprocess output to UTF-8: {0}")]
    InvalidSubprocessUtf8(#[from] std::string::FromUtf8Error),
}
