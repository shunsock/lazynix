//! Pure domain rules for Docker DevShell image caching, error
//! classification, and `docker run` argument construction.
//!
//! Keeping these transformations in `lnix-domain` separates the business
//! specification (what flags isolate the container, how Nix store hashes
//! map to cache tags, how daemon/builder errors are categorized) from
//! the system mechanics in `lnix-infra` (spawning `nix` / `docker`
//! subprocesses, checking terminal file descriptors, resolving host
//! filesystem paths).

use crate::definition::DockerContainerConfig;
use crate::error::{Diagnostic, DockerExecutionError, DockerImageBuildFailureDetail};
use crate::values::{DockerImageReference, DockerVolumeName, DockerVolumeTargetPath, EnvVarName};

/// Flake package attribute built by `nix build .#docker`.
pub const DOCKER_FLAKE_PACKAGE_INSTALLABLE: &str = ".#docker";

/// Repository name embedded in `dockerTools.buildLayeredImage` and used
/// for local store-hash cache tags.
pub const DOCKER_DEVSHELL_IMAGE_NAME: &str = "lazynix-docker-devshell";

/// Default human-friendly tag emitted in `flake.nix` for manual
/// `nix build .#docker && docker load < result` usage.
pub const DOCKER_DEVSHELL_DEFAULT_TAG: &str = "latest";

/// Writable container `HOME` directory prepared inside the image for
/// non-root container users (`docker.user: host` or non-zero `UID:GID`).
pub const DOCKER_NON_ROOT_HOME_DIR: &str = "/home/lazynix";

/// Length of the hash prefix in a Nix store entry basename
/// (`/nix/store/<32-char-hash>-<name>`).
const NIX_STORE_HASH_LEN: usize = 32;

/// Concrete container user identity after resolving `docker.user: host`
/// on the host OS.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ResolvedDockerUser {
    /// Use the image default (`root`, `HOME=/root`).
    #[default]
    Root,
    /// Pass `--user <uid>:<gid>`; when `uid != 0`, also set
    /// `HOME=/home/lazynix` so tools have a writable home directory.
    Numeric { uid: u32, gid: u32 },
}

/// Concrete volume or bind mount after resolving host paths and skipping
/// absent optional bind mounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedDockerVolumeMount {
    Volume {
        source: DockerVolumeName,
        target: DockerVolumeTargetPath,
        readonly: bool,
    },
    Bind {
        host_absolute_path: String,
        target: DockerVolumeTargetPath,
        readonly: bool,
    },
}

/// Existing `docker.hiddenPaths` entry, as a symlink-free path relative
/// to the workspace root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedDockerHiddenPath {
    File(String),
    Directory(String),
}

/// Host-resolved Docker runtime options passed from the infrastructure
/// boundary into [`build_docker_run_arguments`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResolvedDockerRuntimeOptions {
    pub user: ResolvedDockerUser,
    pub volumes: Vec<ResolvedDockerVolumeMount>,
    pub hidden_paths: Vec<ResolvedDockerHiddenPath>,
    pub pass_env: Vec<EnvVarName>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Parsed result of `nix build .#docker --no-link --print-out-paths`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltNixDockerArchive {
    /// Absolute Nix store path of the built OCI tarball.
    pub tarball_store_path: String,
    /// Deterministic local cache tag `lazynix-docker-devshell:<store-hash>`.
    pub cache_image_reference: DockerImageReference,
}

/// Command execution shape requested inside the Docker DevShell container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DockerContainerCommandMode<'a> {
    /// Interactive login-like development shell (`lnix develop --docker`).
    InteractiveShell,
    /// Single command with explicit argv (`lnix run --docker -- <cmd...>`).
    DirectCommand(&'a [String]),
    /// Declared test suite gated by `LAZYNIX_TEST_MODE=1` (`lnix test --docker`).
    TestSuite,
    /// Named task commands joined sequentially with `&&` (`lnix task --docker`).
    SequentialTask(&'a [String]),
}

/// Complete pure input required to construct `docker run` CLI arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockerRunInvocationPlan<'a> {
    pub host_workspace_absolute_path: &'a str,
    pub image_reference: &'a DockerImageReference,
    pub container_config: &'a DockerContainerConfig,
    pub resolved_options: &'a ResolvedDockerRuntimeOptions,
    pub stdio_is_interactive_tty: bool,
    pub command_mode: DockerContainerCommandMode<'a>,
}

/// Parses the stdout of `nix build .#docker --no-link --print-out-paths`
/// into both the tarball store path and its deterministic cache tag
/// `lazynix-docker-devshell:<store-hash>`.
pub fn parse_nix_docker_build_output(
    nix_build_stdout: &str,
) -> Result<BuiltNixDockerArchive, DockerExecutionError> {
    let store_path = nix_build_stdout
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");

    let store_hash = extract_nix_store_hash(store_path)
        .ok_or_else(|| DockerExecutionError::InvalidNixStoreOutputPath(store_path.to_string()))?;

    let cache_image_reference = format!("{DOCKER_DEVSHELL_IMAGE_NAME}:{store_hash}")
        .parse::<DockerImageReference>()
        .expect("DOCKER_DEVSHELL_IMAGE_NAME and 32-char lowercase hex/base32 hash are valid");

    Ok(BuiltNixDockerArchive {
        tarball_store_path: store_path.to_string(),
        cache_image_reference,
    })
}

fn extract_nix_store_hash(store_path: &str) -> Option<&str> {
    if !store_path.starts_with('/') {
        return None;
    }
    let basename = store_path.rsplit('/').next()?;
    let (hash_prefix, remainder) = basename.split_once('-')?;
    if remainder.is_empty() || hash_prefix.len() != NIX_STORE_HASH_LEN {
        return None;
    }
    if !hash_prefix
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return None;
    }
    Some(hash_prefix)
}

/// Resolves the loaded image reference or image ID from `docker load`
/// stdout/stderr, falling back to `lazynix-docker-devshell:latest` when
/// the engine omits a recognized `Loaded image` line.
///
/// Handles output formats produced by Docker and Podman engines across
/// stdout and stderr:
/// - `Loaded image: lazynix-docker-devshell:latest`
/// - `Loaded image ID: sha256:0123456789abcdef...`
/// - `Loaded image(s): localhost/lazynix-docker-devshell:latest`
pub fn resolve_loaded_docker_image_reference(
    docker_load_stdout: &str,
    docker_load_stderr: &str,
) -> DockerImageReference {
    parse_loaded_docker_image_reference(docker_load_stdout)
        .or_else(|| parse_loaded_docker_image_reference(docker_load_stderr))
        .unwrap_or_else(default_loaded_docker_image_reference)
}

fn default_loaded_docker_image_reference() -> DockerImageReference {
    format!("{DOCKER_DEVSHELL_IMAGE_NAME}:{DOCKER_DEVSHELL_DEFAULT_TAG}")
        .parse::<DockerImageReference>()
        .expect("default image name and tag are valid")
}

/// Extracts the loaded image reference or image ID from raw `docker load`
/// output text when present and valid.
fn parse_loaded_docker_image_reference(output_text: &str) -> Option<DockerImageReference> {
    const PREFIXES: &[&str] = &["Loaded image:", "Loaded image ID:", "Loaded image(s):"];

    for line in output_text.lines() {
        let trimmed = line.trim();
        for prefix in PREFIXES {
            if let Some(rest) = trimmed.strip_prefix(prefix)
                && let Ok(parsed) = rest.trim().parse::<DockerImageReference>()
            {
                return Some(parsed);
            }
        }
    }
    None
}

/// Categorizes a failed `nix build .#docker` invocation, distinguishing
/// missing Darwin Linux builders from general build errors.
///
/// NOTE: Nix >= 2.24 replaced the old "a 'X-linux' ... is required to
/// build ..., but I am a 'Y-darwin'" wording with a structured
/// "Cannot build ... Reason: platform mismatch / Required system: 'X-linux' /
/// Current system: 'Y-darwin'" block (one per unbuildable derivation).
/// Both wordings are matched so this stays accurate across Nix versions.
pub fn classify_docker_image_build_failure(
    exit_code: Option<i32>,
    stderr: &str,
) -> DockerExecutionError {
    let trimmed = stderr.trim();
    let requires_linux_builder = (trimmed.contains("is required to build")
        && trimmed.contains("-linux"))
        || (trimmed.contains("Failed to find a machine for remote build")
            && trimmed.contains("linux"))
        || (trimmed.contains("platform mismatch")
            && trimmed.contains("Required system")
            && trimmed.contains("-linux"));

    if requires_linux_builder {
        return DockerExecutionError::LinuxBuilderRequiredForDarwin(trimmed.to_string());
    }

    DockerExecutionError::DockerImageBuildFailed(Box::new(DockerImageBuildFailureDetail {
        exit_code,
        stderr: trimmed.to_string(),
    }))
}

/// Detects whether a failed `docker` CLI invocation failed because the
/// Docker daemon is unreachable / stopped.
pub fn classify_docker_daemon_failure(stderr: &str) -> Option<DockerExecutionError> {
    let trimmed = stderr.trim();
    let is_daemon_unreachable = trimmed.contains("Cannot connect to the Docker daemon")
        || trimmed.contains("Is the docker daemon running")
        || trimmed.contains("error during connect:")
        || (trimmed.contains("dial unix")
            && (trimmed.contains("connect: no such file or directory")
                || trimmed.contains("connect: connection refused")));

    is_daemon_unreachable.then(|| DockerExecutionError::DockerDaemonNotRunning(trimmed.to_string()))
}

/// Categorizes a failed `docker info` reachability probe into either a
/// stopped daemon (`DockerDaemonNotRunning`) or a permission / context
/// access failure (`DockerDaemonAccessFailed`).
pub fn classify_docker_info_failure(stderr: &str) -> DockerExecutionError {
    classify_docker_daemon_failure(stderr).unwrap_or_else(|| {
        DockerExecutionError::DockerDaemonAccessFailed(stderr.trim().to_string())
    })
}

/// Renders one `key=value` field of a `--mount` specification, quoting
/// it according to Go's `encoding/csv` rules when it contains `,` or `"`.
fn format_docker_mount_field(key: &str, value: &str) -> String {
    if value.contains([',', '"']) {
        format!("\"{key}={}\"", value.replace('"', "\"\""))
    } else {
        format!("{key}={value}")
    }
}

/// Formats a `docker run --mount` specification for bind-mounting a host
/// absolute path onto `target`, safely supporting `:`, `,`, and `"` in
/// host directory names.
fn format_docker_bind_mount_spec(
    host_absolute_path: &str,
    target: &str,
    readonly: bool,
) -> Result<String, DockerExecutionError> {
    if !host_absolute_path.starts_with('/')
        || host_absolute_path
            .chars()
            .any(|c| matches!(c, '\0' | '\n' | '\r'))
    {
        return Err(DockerExecutionError::InvalidWorkspaceMountPath(
            host_absolute_path.to_string(),
        ));
    }

    let source_field = format_docker_mount_field("source", host_absolute_path);
    let readonly_suffix = if readonly { ",readonly" } else { "" };
    Ok(format!(
        "type=bind,{source_field},target={target}{readonly_suffix}"
    ))
}

/// Formats the read-only mount that conceals a workspace entry: files
/// read as empty through `/dev/null`, directories through an empty tmpfs.
fn format_docker_hidden_path_mount_spec(
    hidden_path: &ResolvedDockerHiddenPath,
    workdir: &str,
) -> String {
    let (mount_source, relative) = match hidden_path {
        ResolvedDockerHiddenPath::File(relative) => ("type=bind,source=/dev/null", relative),
        ResolvedDockerHiddenPath::Directory(relative) => ("type=tmpfs", relative),
    };
    let target_field = format_docker_mount_field("target", &format!("{workdir}/{relative}"));
    format!("{mount_source},{target_field},readonly")
}

/// Formats a `docker run --mount` specification for a named Docker volume.
fn format_docker_volume_mount_spec(
    volume_name: &DockerVolumeName,
    target: &DockerVolumeTargetPath,
    readonly: bool,
) -> String {
    let readonly_suffix = if readonly { ",readonly" } else { "" };
    format!(
        "type=volume,source={},target={}{readonly_suffix}",
        volume_name.as_str(),
        target.as_str()
    )
}

/// Builds the complete `docker` argv (starting with `"run"`) for the
/// given invocation plan.
pub fn build_docker_run_arguments(
    plan: &DockerRunInvocationPlan<'_>,
) -> Result<Vec<String>, DockerExecutionError> {
    let config = plan.container_config;
    let resolved = plan.resolved_options;
    let workspace_mount_spec = format_docker_bind_mount_spec(
        plan.host_workspace_absolute_path,
        config.workdir.as_str(),
        config.readonly,
    )?;

    let mut args = vec![
        "run".to_string(),
        "--rm".to_string(),
        "--init".to_string(),
        if plan.stdio_is_interactive_tty {
            "-it".to_string()
        } else {
            "-i".to_string()
        },
    ];

    if let Some(platform) = config.explicit_docker_platform() {
        args.push("--platform".to_string());
        args.push(platform);
    }

    args.push("--network".to_string());
    args.push(config.network.as_str().to_string());

    for port_mapping in &config.ports {
        args.push("-p".to_string());
        args.push(port_mapping.as_str().to_string());
    }

    if let ResolvedDockerUser::Numeric { uid, gid } = resolved.user {
        args.push("--user".to_string());
        args.push(format!("{uid}:{gid}"));
        if uid != 0 {
            args.push("-e".to_string());
            args.push(format!("HOME={DOCKER_NON_ROOT_HOME_DIR}"));
        }
    }

    for env_name in &resolved.pass_env {
        args.push("-e".to_string());
        args.push(env_name.as_str().to_string());
    }

    args.push("--mount".to_string());
    args.push(workspace_mount_spec);

    for mount in &resolved.volumes {
        let spec = match mount {
            ResolvedDockerVolumeMount::Volume {
                source,
                target,
                readonly,
            } => format_docker_volume_mount_spec(source, target, *readonly),
            ResolvedDockerVolumeMount::Bind {
                host_absolute_path,
                target,
                readonly,
            } => format_docker_bind_mount_spec(host_absolute_path, target.as_str(), *readonly)?,
        };
        args.push("--mount".to_string());
        args.push(spec);
    }

    for hidden_path in &resolved.hidden_paths {
        args.push("--mount".to_string());
        args.push(format_docker_hidden_path_mount_spec(
            hidden_path,
            config.workdir.as_str(),
        ));
    }

    args.push("-w".to_string());
    args.push(config.workdir.as_str().to_string());

    if matches!(plan.command_mode, DockerContainerCommandMode::TestSuite) {
        args.push("-e".to_string());
        args.push("LAZYNIX_TEST_MODE=1".to_string());
    }

    args.push(plan.image_reference.as_str().to_string());

    match plan.command_mode {
        DockerContainerCommandMode::InteractiveShell => {}
        DockerContainerCommandMode::DirectCommand(command_args) => {
            args.extend(command_args.iter().cloned());
        }
        DockerContainerCommandMode::TestSuite => {
            // NOTE: shellHook runs only when args are given;
            // no-op triggers LAZYNIX_TEST_MODE, no shell.
            args.push("true".to_string());
        }
        DockerContainerCommandMode::SequentialTask(task_commands) => {
            args.push("sh".to_string());
            args.push("-c".to_string());
            args.push(task_commands.join(" && "));
        }
    }

    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_STORE_PATH: &str =
        "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-lazynix-docker-devshell.tar.gz";

    #[test]
    fn parses_tarball_path_and_cache_reference_from_nix_build_output() {
        let stdout = format!("building...\n{SAMPLE_STORE_PATH}\n");
        let parsed = parse_nix_docker_build_output(&stdout).unwrap();

        assert_eq!(parsed.tarball_store_path, SAMPLE_STORE_PATH);
        assert_eq!(
            parsed.cache_image_reference.as_str(),
            "lazynix-docker-devshell:0123456789abcdfghijklmnpqrsvwxyz"
        );
    }

    #[test]
    fn rejects_malformed_nix_store_output_paths() {
        for bad in [
            "",
            "relative/store/0123456789abcdfghijklmnpqrsvwxyz-img.tar.gz",
            "/nix/store/short-img.tar.gz",
            "/nix/store/0123456789ABCDFGHIJKLMNPQRSVWXYZ-img.tar.gz",
            "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-",
        ] {
            assert!(
                matches!(
                    parse_nix_docker_build_output(bad),
                    Err(DockerExecutionError::InvalidNixStoreOutputPath(_))
                ),
                "should reject {bad:?}"
            );
        }
    }

    #[test]
    fn resolves_loaded_image_across_docker_podman_stderr_and_fallback() {
        assert_eq!(
            resolve_loaded_docker_image_reference(
                "7413c47ba209: Loading layer\nLoaded image: lazynix-docker-devshell:latest\n",
                ""
            )
            .as_str(),
            "lazynix-docker-devshell:latest"
        );
        assert_eq!(
            resolve_loaded_docker_image_reference("Loaded image ID: sha256:deadbeef1234\n", "")
                .as_str(),
            "sha256:deadbeef1234"
        );
        assert_eq!(
            resolve_loaded_docker_image_reference(
                "",
                "Loaded image(s): localhost/lazynix-docker-devshell:latest\n"
            )
            .as_str(),
            "localhost/lazynix-docker-devshell:latest"
        );
        assert_eq!(
            resolve_loaded_docker_image_reference("unrecognized output", "").as_str(),
            "lazynix-docker-devshell:latest"
        );
    }

    #[test]
    fn classifies_missing_darwin_linux_builder_distinctly() {
        let stderr = "error: a 'aarch64-linux' with features {} is required to build '/nix/store/abc.drv', but I am a 'aarch64-darwin'";

        let err = classify_docker_image_build_failure(Some(1), stderr);

        assert!(matches!(
            err,
            DockerExecutionError::LinuxBuilderRequiredForDarwin(_)
        ));
    }

    #[test]
    fn classifies_modern_nix_platform_mismatch_error_as_missing_linux_builder() {
        // NOTE: Nix >= 2.24 wording (seen on Nix 2.34), replacing the
        // older "is required to build ..., but I am a ..." phrasing.
        let stderr = "error: Cannot build '/nix/store/abc-group.drv'.\n       Reason: platform mismatch\n       Required system: 'x86_64-linux'\n       Current system: 'aarch64-darwin'\n";

        let err = classify_docker_image_build_failure(Some(1), stderr);

        assert!(matches!(
            err,
            DockerExecutionError::LinuxBuilderRequiredForDarwin(_)
        ));
    }

    #[test]
    fn classifies_generic_nix_build_failure_preserving_exit_code() {
        let err = classify_docker_image_build_failure(Some(1), "error: syntax error");

        match err {
            DockerExecutionError::DockerImageBuildFailed(detail) => {
                assert_eq!(detail.exit_code, Some(1));
                assert_eq!(detail.stderr, "error: syntax error");
            }
            other => panic!("unexpected error variant: {other:?}"),
        }
    }

    #[test]
    fn classifies_stopped_daemon_separately_from_permission_denied() {
        let stopped_stderr = "Cannot connect to the Docker daemon at unix:///var/run/docker.sock. Is the docker daemon running?";
        assert!(matches!(
            classify_docker_info_failure(stopped_stderr),
            DockerExecutionError::DockerDaemonNotRunning(_)
        ));

        let permission_stderr = "permission denied while trying to connect to the Docker daemon socket at unix:///var/run/docker.sock";
        assert!(matches!(
            classify_docker_info_failure(permission_stderr),
            DockerExecutionError::DockerDaemonAccessFailed(_)
        ));
    }

    #[test]
    fn formats_bind_mount_supporting_colons_csv_quoting_and_readonly() {
        assert_eq!(
            format_docker_bind_mount_spec("/Users/dev/app:v2", "/workspace", false).unwrap(),
            "type=bind,source=/Users/dev/app:v2,target=/workspace"
        );
        assert_eq!(
            format_docker_bind_mount_spec("/Users/dev/a,b\"c", "/workspace", true).unwrap(),
            "type=bind,\"source=/Users/dev/a,b\"\"c\",target=/workspace,readonly"
        );
        assert!(matches!(
            format_docker_bind_mount_spec("relative/path", "/workspace", false),
            Err(DockerExecutionError::InvalidWorkspaceMountPath(_))
        ));
        assert!(matches!(
            format_docker_bind_mount_spec("/bad\npath", "/workspace", false),
            Err(DockerExecutionError::InvalidWorkspaceMountPath(_))
        ));
    }

    #[test]
    fn builds_docker_run_arguments_with_init_and_mount_for_cross_arch_command() {
        let config: DockerContainerConfig = serde_yaml::from_str(
            r#"
os: linux
arch: x86_64
workdir: /app
network: none
ports:
  - "127.0.0.1:8080:8080"
"#,
        )
        .unwrap();
        let resolved = ResolvedDockerRuntimeOptions::default();
        let image: DockerImageReference = "lazynix-docker-devshell:hash123".parse().unwrap();
        let cmd = vec!["pytest".to_string(), "-q".to_string()];

        let args = build_docker_run_arguments(&DockerRunInvocationPlan {
            host_workspace_absolute_path: "/Users/dev/project:v1",
            image_reference: &image,
            container_config: &config,
            resolved_options: &resolved,
            stdio_is_interactive_tty: false,
            command_mode: DockerContainerCommandMode::DirectCommand(&cmd),
        })
        .unwrap();

        assert_eq!(
            args,
            vec![
                "run",
                "--rm",
                "--init",
                "-i",
                "--platform",
                "linux/amd64",
                "--network",
                "none",
                "-p",
                "127.0.0.1:8080:8080",
                "--mount",
                "type=bind,source=/Users/dev/project:v1,target=/app",
                "-w",
                "/app",
                "lazynix-docker-devshell:hash123",
                "pytest",
                "-q",
            ]
        );
    }

    #[test]
    fn builds_docker_run_arguments_with_readonly_user_pass_env_and_volumes() {
        let config: DockerContainerConfig = serde_yaml::from_str(
            r#"
workdir: /workspace
readonly: true
user: host
"#,
        )
        .unwrap();
        let resolved = ResolvedDockerRuntimeOptions {
            user: ResolvedDockerUser::Numeric {
                uid: 1000,
                gid: 1000,
            },
            pass_env: vec!["GITHUB_TOKEN".parse().unwrap()],
            volumes: vec![
                ResolvedDockerVolumeMount::Volume {
                    source: "poc-uv-cache".parse().unwrap(),
                    target: "/home/lazynix/.cache/uv".parse().unwrap(),
                    readonly: false,
                },
                ResolvedDockerVolumeMount::Bind {
                    host_absolute_path: "/Users/dev/.gitconfig".to_string(),
                    target: "/home/lazynix/.gitconfig".parse().unwrap(),
                    readonly: true,
                },
            ],
            ..ResolvedDockerRuntimeOptions::default()
        };
        let image: DockerImageReference = "lazynix-docker-devshell:hash123".parse().unwrap();

        let args = build_docker_run_arguments(&DockerRunInvocationPlan {
            host_workspace_absolute_path: "/repo",
            image_reference: &image,
            container_config: &config,
            resolved_options: &resolved,
            stdio_is_interactive_tty: false,
            command_mode: DockerContainerCommandMode::InteractiveShell,
        })
        .unwrap();

        assert_eq!(
            args,
            vec![
                "run",
                "--rm",
                "--init",
                "-i",
                "--network",
                "bridge",
                "--user",
                "1000:1000",
                "-e",
                "HOME=/home/lazynix",
                "-e",
                "GITHUB_TOKEN",
                "--mount",
                "type=bind,source=/repo,target=/workspace,readonly",
                "--mount",
                "type=volume,source=poc-uv-cache,target=/home/lazynix/.cache/uv",
                "--mount",
                "type=bind,source=/Users/dev/.gitconfig,target=/home/lazynix/.gitconfig,readonly",
                "-w",
                "/workspace",
                "lazynix-docker-devshell:hash123",
            ]
        );
    }

    #[test]
    fn masks_hidden_files_and_directories_read_only_under_workdir() {
        let config: DockerContainerConfig = serde_yaml::from_str("workdir: /app").unwrap();
        let resolved = ResolvedDockerRuntimeOptions {
            hidden_paths: vec![
                ResolvedDockerHiddenPath::File(".env".to_string()),
                ResolvedDockerHiddenPath::File("a,\"b".to_string()),
                ResolvedDockerHiddenPath::Directory("config/secrets".to_string()),
            ],
            ..ResolvedDockerRuntimeOptions::default()
        };
        let image: DockerImageReference = "lazynix-docker-devshell:hash123".parse().unwrap();

        let args = build_docker_run_arguments(&DockerRunInvocationPlan {
            host_workspace_absolute_path: "/repo",
            image_reference: &image,
            container_config: &config,
            resolved_options: &resolved,
            stdio_is_interactive_tty: false,
            command_mode: DockerContainerCommandMode::InteractiveShell,
        })
        .unwrap();

        let mounts: Vec<&str> = args
            .windows(2)
            .filter(|pair| pair[0] == "--mount")
            .map(|pair| pair[1].as_str())
            .collect();
        assert_eq!(
            mounts,
            vec![
                "type=bind,source=/repo,target=/app",
                "type=bind,source=/dev/null,target=/app/.env,readonly",
                "type=bind,source=/dev/null,\"target=/app/a,\"\"b\",readonly",
                "type=tmpfs,target=/app/config/secrets,readonly",
            ]
        );
    }

    #[test]
    fn numeric_root_user_passes_user_flag_without_overriding_home() {
        let config = DockerContainerConfig::default();
        let resolved = ResolvedDockerRuntimeOptions {
            user: ResolvedDockerUser::Numeric { uid: 0, gid: 0 },
            ..ResolvedDockerRuntimeOptions::default()
        };
        let image: DockerImageReference = "lazynix-docker-devshell:hash123".parse().unwrap();

        let args = build_docker_run_arguments(&DockerRunInvocationPlan {
            host_workspace_absolute_path: "/repo",
            image_reference: &image,
            container_config: &config,
            resolved_options: &resolved,
            stdio_is_interactive_tty: false,
            command_mode: DockerContainerCommandMode::InteractiveShell,
        })
        .unwrap();

        assert!(args.windows(2).any(|w| w == ["--user", "0:0"]));
        assert!(!args.iter().any(|a| a.starts_with("HOME=")));
    }

    #[test]
    fn builds_docker_run_arguments_for_interactive_shell_test_and_task() {
        let config = DockerContainerConfig::default();
        let resolved = ResolvedDockerRuntimeOptions::default();
        let image: DockerImageReference = "lazynix-docker-devshell:hash123".parse().unwrap();

        let shell_args = build_docker_run_arguments(&DockerRunInvocationPlan {
            host_workspace_absolute_path: "/repo",
            image_reference: &image,
            container_config: &config,
            resolved_options: &resolved,
            stdio_is_interactive_tty: true,
            command_mode: DockerContainerCommandMode::InteractiveShell,
        })
        .unwrap();
        assert!(shell_args.contains(&"--init".to_string()));
        assert!(shell_args.contains(&"-it".to_string()));
        assert!(!shell_args.contains(&"--platform".to_string()));
        assert_eq!(
            shell_args.last().unwrap(),
            "lazynix-docker-devshell:hash123"
        );

        let test_args = build_docker_run_arguments(&DockerRunInvocationPlan {
            host_workspace_absolute_path: "/repo",
            image_reference: &image,
            container_config: &config,
            resolved_options: &resolved,
            stdio_is_interactive_tty: false,
            command_mode: DockerContainerCommandMode::TestSuite,
        })
        .unwrap();
        assert!(
            test_args
                .windows(2)
                .any(|w| w == ["-e", "LAZYNIX_TEST_MODE=1"])
        );
        assert_eq!(test_args.last().unwrap(), "true");

        let task_commands = vec!["cargo fmt".to_string(), "cargo test".to_string()];
        let task_args = build_docker_run_arguments(&DockerRunInvocationPlan {
            host_workspace_absolute_path: "/repo",
            image_reference: &image,
            container_config: &config,
            resolved_options: &resolved,
            stdio_is_interactive_tty: false,
            command_mode: DockerContainerCommandMode::SequentialTask(&task_commands),
        })
        .unwrap();
        assert_eq!(
            &task_args[task_args.len() - 3..],
            &["sh", "-c", "cargo fmt && cargo test"]
        );
    }
}
