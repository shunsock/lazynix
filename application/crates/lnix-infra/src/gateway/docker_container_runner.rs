//! Subprocess-backed [`DockerContainerRunner`].
//!
//! All pure decisions (store-hash cache tag derivation, `docker load`
//! output parsing, error classification, and `docker run` argument
//! assembly) live in `lnix_domain::service::docker_runtime`. This
//! adapter owns only the OS boundary: verifying `flake.nix` exists on
//! disk, spawning `nix` / `docker`, checking terminal descriptors, and
//! canonicalizing the host workspace path.

use std::collections::{BTreeSet, HashSet};
use std::env;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::Command;

use lnix_domain::interface::gateway::DockerContainerRunner;
use lnix_domain::{
    BuiltNixDockerArchive, DOCKER_FLAKE_PACKAGE_INSTALLABLE, Diagnostic,
    DockerContainerCommandMode, DockerContainerConfig, DockerContainerUser, DockerExecutionError,
    DockerHiddenPath, DockerImageReference, DockerRunInvocationPlan, DockerVolumeMount,
    ResolvedDockerHiddenPath, ResolvedDockerRuntimeOptions, ResolvedDockerUser,
    ResolvedDockerVolumeMount, build_docker_run_arguments, classify_docker_daemon_failure,
    classify_docker_image_build_failure, classify_docker_info_failure,
    parse_nix_docker_build_output, resolve_loaded_docker_image_reference,
};

use crate::paths::WorkspacePaths;
use crate::process::{Captured, run_inherit_status};

/// Program path and any fixed leading arguments (empty in production;
/// `sh -c <script> <arg0>` in tests so parallel `fork()` calls never hit
/// Linux `ETXTBSY` on newly written script files).
#[derive(Debug, Clone)]
struct SubprocessExecutable {
    program: PathBuf,
    leading_args: Vec<String>,
}

impl SubprocessExecutable {
    fn binary(name: impl Into<PathBuf>) -> Self {
        Self {
            program: name.into(),
            leading_args: Vec::new(),
        }
    }

    #[cfg(test)]
    fn inline_shell_script(script: &str) -> Self {
        Self {
            program: PathBuf::from("sh"),
            leading_args: vec![
                "-c".to_string(),
                script.to_string(),
                "fake-subprocess".to_string(),
            ],
        }
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.leading_args);
        cmd
    }
}

/// Concrete [`DockerContainerRunner`] invoking `nix` and `docker`
/// subprocesses anchored to [`WorkspacePaths`].
pub struct SubprocessDockerContainerRunner {
    paths: WorkspacePaths,
    nix_executable: SubprocessExecutable,
    docker_executable: SubprocessExecutable,
}

impl SubprocessDockerContainerRunner {
    pub fn new(paths: WorkspacePaths) -> Self {
        Self {
            paths,
            nix_executable: SubprocessExecutable::binary("nix"),
            docker_executable: SubprocessExecutable::binary("docker"),
        }
    }

    #[cfg(test)]
    fn with_executables(
        paths: WorkspacePaths,
        nix_executable: SubprocessExecutable,
        docker_executable: SubprocessExecutable,
    ) -> Self {
        Self {
            paths,
            nix_executable,
            docker_executable,
        }
    }

    fn nix_command(&self) -> Command {
        let mut command = self.nix_executable.command();
        command.current_dir(self.paths.config_dir());
        command
    }

    fn docker_command(&self) -> Command {
        self.docker_executable.command()
    }

    fn capture_nix(&self, mut command: Command) -> Result<Captured, DockerExecutionError> {
        let output = command.output()?;
        Ok(Captured::from_output(output)?)
    }

    fn capture_docker(&self, mut command: Command) -> Result<Captured, DockerExecutionError> {
        let output = command.output().map_err(map_docker_spawn_error)?;
        Ok(Captured::from_output(output)?)
    }

    fn verify_flake_file_present(&self) -> Result<(), DockerExecutionError> {
        let flake_file = self.paths.flake_file();
        if !flake_file.is_file() {
            return Err(DockerExecutionError::FlakeFileNotFound(
                flake_file.display().to_string(),
            ));
        }
        Ok(())
    }

    fn verify_docker_daemon_reachable(&self) -> Result<(), DockerExecutionError> {
        let mut command = self.docker_command();
        command
            .arg("info")
            .arg("--format")
            .arg("{{.ServerVersion}}");
        let captured = self.capture_docker(command)?;
        if captured.success {
            return Ok(());
        }
        Err(classify_docker_info_failure(&captured.stderr))
    }

    fn build_nix_docker_tarball(&self) -> Result<BuiltNixDockerArchive, DockerExecutionError> {
        let mut command = self.nix_command();
        command
            .arg("build")
            .arg(DOCKER_FLAKE_PACKAGE_INSTALLABLE)
            .arg("--no-link")
            .arg("--print-out-paths");

        let captured = self.capture_nix(command)?;
        if !captured.success {
            return Err(classify_docker_image_build_failure(
                captured.exit_code,
                &captured.stderr,
            ));
        }

        parse_nix_docker_build_output(&captured.stdout)
    }

    fn is_image_already_cached(
        &self,
        cache_reference: &DockerImageReference,
    ) -> Result<bool, DockerExecutionError> {
        let mut command = self.docker_command();
        command
            .arg("image")
            .arg("inspect")
            .arg(cache_reference.as_str());
        let captured = self.capture_docker(command)?;
        if captured.success {
            return Ok(true);
        }
        if let Some(daemon_err) = classify_docker_daemon_failure(&captured.stderr) {
            return Err(daemon_err);
        }
        Ok(false)
    }

    fn load_and_tag_image_tarball(
        &self,
        archive: &BuiltNixDockerArchive,
    ) -> Result<(), DockerExecutionError> {
        let mut load_command = self.docker_command();
        load_command
            .arg("load")
            .arg("-i")
            .arg(&archive.tarball_store_path);
        let loaded = self.capture_docker(load_command)?;
        if !loaded.success {
            return Err(
                classify_docker_daemon_failure(&loaded.stderr).unwrap_or_else(|| {
                    DockerExecutionError::DockerImageLoadFailed(loaded.stderr.trim().to_string())
                }),
            );
        }

        let loaded_reference =
            resolve_loaded_docker_image_reference(&loaded.stdout, &loaded.stderr);

        if loaded_reference != archive.cache_image_reference {
            let mut tag_command = self.docker_command();
            tag_command
                .arg("tag")
                .arg(loaded_reference.as_str())
                .arg(archive.cache_image_reference.as_str());
            let tagged = self.capture_docker(tag_command)?;
            if !tagged.success {
                return Err(DockerExecutionError::DockerImageTagFailed(
                    tagged.stderr.trim().to_string(),
                ));
            }
        }

        Ok(())
    }

    fn resolve_runtime_options_with_host_context(
        &self,
        docker_config: &DockerContainerConfig,
        home_dir: Option<&Path>,
        env_exists: impl Fn(&str) -> bool,
        host_uid_gid: impl FnOnce() -> Result<(u32, u32), DockerExecutionError>,
    ) -> Result<ResolvedDockerRuntimeOptions, DockerExecutionError> {
        let user = match docker_config.user {
            DockerContainerUser::Root => ResolvedDockerUser::Root,
            DockerContainerUser::UidGid { uid, gid } => ResolvedDockerUser::Numeric { uid, gid },
            DockerContainerUser::Host => {
                let (uid, gid) = host_uid_gid()?;
                ResolvedDockerUser::Numeric { uid, gid }
            }
        };

        let mut diagnostics = Vec::new();
        let mut pass_env = Vec::new();
        let mut seen_env = HashSet::new();
        for env_name in &docker_config.pass_env {
            if !seen_env.insert(env_name.as_str()) {
                continue;
            }
            if env_exists(env_name.as_str()) {
                pass_env.push(env_name.clone());
            } else {
                diagnostics.push(Diagnostic::DockerMissingPassEnv(
                    env_name.as_str().to_string(),
                ));
            }
        }

        let mut volumes = Vec::new();
        for mount in &docker_config.volumes {
            match mount {
                DockerVolumeMount::Volume {
                    source,
                    target,
                    readonly,
                } => {
                    volumes.push(ResolvedDockerVolumeMount::Volume {
                        source: source.clone(),
                        target: target.clone(),
                        readonly: *readonly,
                    });
                }
                DockerVolumeMount::Bind {
                    source,
                    target,
                    readonly,
                    optional,
                } => {
                    let candidate = expand_bind_source_path(
                        source.as_str(),
                        self.paths.config_dir(),
                        home_dir,
                    )?;
                    match fs::canonicalize(&candidate) {
                        Ok(canonical) => {
                            let host_absolute_path = canonical
                                .to_str()
                                .ok_or_else(|| {
                                    DockerExecutionError::InvalidWorkspaceMountPath(
                                        canonical.display().to_string(),
                                    )
                                })?
                                .to_string();
                            volumes.push(ResolvedDockerVolumeMount::Bind {
                                host_absolute_path,
                                target: target.clone(),
                                readonly: *readonly,
                            });
                        }
                        Err(err) if err.kind() == io::ErrorKind::NotFound => {
                            if *optional {
                                diagnostics.push(Diagnostic::DockerOptionalBindMountSkipped {
                                    source: source.as_str().to_string(),
                                    target: target.as_str().to_string(),
                                });
                            } else {
                                return Err(DockerExecutionError::BindMountSourceNotFound {
                                    host_source: source.as_str().to_string(),
                                    resolved_path: candidate.display().to_string(),
                                });
                            }
                        }
                        Err(err) => {
                            return Err(DockerExecutionError::BindMountResolutionFailed {
                                host_source: source.as_str().to_string(),
                                detail: err.to_string(),
                            });
                        }
                    }
                }
            }
        }

        let (hidden_paths, hidden_path_diagnostics) =
            resolve_hidden_paths(&docker_config.hidden_paths, self.paths.config_dir())?;
        diagnostics.extend(hidden_path_diagnostics);

        Ok(ResolvedDockerRuntimeOptions {
            user,
            volumes,
            hidden_paths,
            pass_env,
            diagnostics,
        })
    }

    fn run_container_with_mode(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        resolved_options: &ResolvedDockerRuntimeOptions,
        command_mode: DockerContainerCommandMode<'_>,
    ) -> Result<i32, DockerExecutionError> {
        let canonical_workspace = fs::canonicalize(self.paths.config_dir())
            .map_err(DockerExecutionError::WorkspaceResolutionFailed)?;
        let workspace_str = canonical_workspace.to_str().ok_or_else(|| {
            DockerExecutionError::InvalidWorkspaceMountPath(
                canonical_workspace.display().to_string(),
            )
        })?;
        let stdio_is_interactive_tty = io::stdin().is_terminal() && io::stdout().is_terminal();

        let args = build_docker_run_arguments(&DockerRunInvocationPlan {
            host_workspace_absolute_path: workspace_str,
            image_reference: image,
            container_config: docker_config,
            resolved_options,
            stdio_is_interactive_tty,
            command_mode,
        })?;

        let mut command = self.docker_command();
        command.args(&args);
        let status = run_inherit_status(command).map_err(map_docker_spawn_error)?;
        status
            .code()
            .ok_or(DockerExecutionError::ContainerExitedWithoutStatus)
    }
}

fn expand_bind_source_path(
    raw_source: &str,
    workspace_dir: &Path,
    home_dir: Option<&Path>,
) -> Result<PathBuf, DockerExecutionError> {
    if raw_source == "~" {
        return home_dir
            .map(Path::to_path_buf)
            .ok_or_else(|| DockerExecutionError::HomeDirectoryNotSet(raw_source.to_string()));
    }
    if let Some(rest) = raw_source.strip_prefix("~/") {
        let home = home_dir
            .ok_or_else(|| DockerExecutionError::HomeDirectoryNotSet(raw_source.to_string()))?;
        return Ok(home.join(rest));
    }
    let path = Path::new(raw_source);
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(workspace_dir.join(path))
    }
}

/// Resolves `docker.hiddenPaths` to the real workspace entries to mask.
///
/// Symlinks are followed so the mask covers the entry holding the
/// content rather than only one of its names. Links leaving the workspace
/// need no mask because their destination is not mounted. Entries beneath
/// an already hidden directory are dropped: Docker cannot create a mount
/// point inside that directory's read-only mask.
fn resolve_hidden_paths(
    hidden_paths: &[DockerHiddenPath],
    workspace_dir: &Path,
) -> Result<(Vec<ResolvedDockerHiddenPath>, Vec<Diagnostic>), DockerExecutionError> {
    if hidden_paths.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let workspace =
        fs::canonicalize(workspace_dir).map_err(DockerExecutionError::WorkspaceResolutionFailed)?;

    let mut diagnostics = Vec::new();
    let mut existing = BTreeSet::new();
    for hidden in hidden_paths {
        match fs::canonicalize(workspace.join(hidden.as_str())) {
            Ok(canonical) => {
                if let Ok(relative) = canonical.strip_prefix(&workspace) {
                    existing.insert(relative.to_path_buf());
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                diagnostics.push(Diagnostic::DockerHiddenPathNotFound(
                    hidden.as_str().to_string(),
                ));
            }
            Err(err) => {
                return Err(DockerExecutionError::HiddenPathResolutionFailed {
                    hidden_path: hidden.as_str().to_string(),
                    detail: err.to_string(),
                });
            }
        }
    }

    let resolved = existing
        .iter()
        .filter(|path| {
            !path
                .ancestors()
                .skip(1)
                .any(|ancestor| existing.contains(ancestor))
        })
        .map(|path| {
            let relative = path
                .to_str()
                .filter(|relative| !relative.is_empty() && !relative.contains(['\n', '\r']))
                .ok_or_else(|| DockerExecutionError::HiddenPathResolutionFailed {
                    hidden_path: path.display().to_string(),
                    detail: "it resolves to the workspace itself or to a name Docker cannot mount"
                        .to_string(),
                })?
                .to_string();
            Ok(if workspace.join(path).is_dir() {
                ResolvedDockerHiddenPath::Directory(relative)
            } else {
                ResolvedDockerHiddenPath::File(relative)
            })
        })
        .collect::<Result<Vec<_>, DockerExecutionError>>()?;
    Ok((resolved, diagnostics))
}

#[cfg(unix)]
fn current_host_uid_gid() -> Result<(u32, u32), DockerExecutionError> {
    unsafe extern "C" {
        fn getuid() -> u32;
        fn getgid() -> u32;
    }
    // SAFETY: POSIX `getuid` and `getgid` are thread-safe, have no
    // preconditions, and always succeed.
    Ok(unsafe { (getuid(), getgid()) })
}

#[cfg(not(unix))]
fn current_host_uid_gid() -> Result<(u32, u32), DockerExecutionError> {
    Err(DockerExecutionError::HostUserResolutionUnsupported)
}

fn map_docker_spawn_error(err: io::Error) -> DockerExecutionError {
    if err.kind() == io::ErrorKind::NotFound {
        DockerExecutionError::DockerCliNotFound
    } else {
        DockerExecutionError::SubprocessSpawnFailed(err)
    }
}

impl DockerContainerRunner for SubprocessDockerContainerRunner {
    fn resolve_runtime_options(
        &self,
        docker_config: &DockerContainerConfig,
    ) -> Result<ResolvedDockerRuntimeOptions, DockerExecutionError> {
        let home_dir = env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        self.resolve_runtime_options_with_host_context(
            docker_config,
            home_dir.as_deref(),
            |name| env::var_os(name).is_some(),
            current_host_uid_gid,
        )
    }

    fn prepare_dev_shell_image(&self) -> Result<DockerImageReference, DockerExecutionError> {
        self.verify_flake_file_present()?;
        self.verify_docker_daemon_reachable()?;
        let archive = self.build_nix_docker_tarball()?;
        if !self.is_image_already_cached(&archive.cache_image_reference)? {
            self.load_and_tag_image_tarball(&archive)?;
        }
        Ok(archive.cache_image_reference)
    }

    fn enter_interactive_shell(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        resolved_options: &ResolvedDockerRuntimeOptions,
    ) -> Result<(), DockerExecutionError> {
        match self.run_container_with_mode(
            image,
            docker_config,
            resolved_options,
            DockerContainerCommandMode::InteractiveShell,
        )? {
            0 => Ok(()),
            code => Err(DockerExecutionError::ContainerNonZeroExit(code)),
        }
    }

    fn execute_command(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        resolved_options: &ResolvedDockerRuntimeOptions,
        command_args: &[String],
    ) -> Result<i32, DockerExecutionError> {
        self.run_container_with_mode(
            image,
            docker_config,
            resolved_options,
            DockerContainerCommandMode::DirectCommand(command_args),
        )
    }

    fn execute_test_suite(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        resolved_options: &ResolvedDockerRuntimeOptions,
    ) -> Result<i32, DockerExecutionError> {
        self.run_container_with_mode(
            image,
            docker_config,
            resolved_options,
            DockerContainerCommandMode::TestSuite,
        )
    }

    fn execute_sequential_task(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        resolved_options: &ResolvedDockerRuntimeOptions,
        task_commands: &[String],
    ) -> Result<i32, DockerExecutionError> {
        self.run_container_with_mode(
            image,
            docker_config,
            resolved_options,
            DockerContainerCommandMode::SequentialTask(task_commands),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const STORE_TARBALL: &str =
        "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-lazynix-docker-devshell.tar.gz";

    fn setup_workspace_with_flake() -> TempDir {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("flake.nix"), "{}").unwrap();
        dir
    }

    #[test]
    fn refuses_to_traverse_parent_directories_when_flake_file_is_missing() {
        let dir = TempDir::new().unwrap();
        let runner = SubprocessDockerContainerRunner::with_executables(
            WorkspacePaths::new(dir.path()),
            SubprocessExecutable::binary("nix"),
            SubprocessExecutable::binary("docker"),
        );

        let result = runner.prepare_dev_shell_image();

        assert!(matches!(
            result,
            Err(DockerExecutionError::FlakeFileNotFound(_))
        ));
    }

    #[test]
    fn maps_missing_docker_binary_to_docker_cli_not_found() {
        let dir = setup_workspace_with_flake();
        let runner = SubprocessDockerContainerRunner::with_executables(
            WorkspacePaths::new(dir.path()),
            SubprocessExecutable::binary("nix"),
            SubprocessExecutable::binary(dir.path().join("nonexistent-docker-binary")),
        );

        let result = runner.prepare_dev_shell_image();

        assert!(matches!(
            result,
            Err(DockerExecutionError::DockerCliNotFound)
        ));
    }

    #[test]
    fn fails_fast_before_nix_build_when_docker_daemon_is_stopped() {
        let dir = setup_workspace_with_flake();
        let nix_marker = dir.path().join("nix_called");
        let fake_nix = SubprocessExecutable::inline_shell_script(&format!(
            "touch '{}'; exit 0",
            nix_marker.display()
        ));
        let fake_docker = SubprocessExecutable::inline_shell_script(
            "echo 'Cannot connect to the Docker daemon' >&2; exit 1",
        );
        let runner = SubprocessDockerContainerRunner::with_executables(
            WorkspacePaths::new(dir.path()),
            fake_nix,
            fake_docker,
        );

        let result = runner.prepare_dev_shell_image();

        assert!(matches!(
            result,
            Err(DockerExecutionError::DockerDaemonNotRunning(_))
        ));
        assert!(
            !nix_marker.exists(),
            "nix build must not run when Docker daemon is unreachable"
        );
    }

    #[test]
    fn classifies_socket_permission_error_as_daemon_access_failed() {
        let dir = setup_workspace_with_flake();
        let fake_nix = SubprocessExecutable::inline_shell_script("exit 0");
        let fake_docker = SubprocessExecutable::inline_shell_script(
            "echo 'permission denied while trying to connect to /var/run/docker.sock' >&2; exit 1",
        );
        let runner = SubprocessDockerContainerRunner::with_executables(
            WorkspacePaths::new(dir.path()),
            fake_nix,
            fake_docker,
        );

        let result = runner.prepare_dev_shell_image();

        assert!(matches!(
            result,
            Err(DockerExecutionError::DockerDaemonAccessFailed(_))
        ));
    }

    #[test]
    fn skips_docker_load_when_store_hash_tag_is_already_cached() {
        let dir = setup_workspace_with_flake();
        let log_file = dir.path().join("docker.log");
        let fake_nix =
            SubprocessExecutable::inline_shell_script(&format!("echo '{STORE_TARBALL}'"));
        let fake_docker = SubprocessExecutable::inline_shell_script(&format!(
            "echo \"$*\" >> '{}'; exit 0",
            log_file.display()
        ));
        let runner = SubprocessDockerContainerRunner::with_executables(
            WorkspacePaths::new(dir.path()),
            fake_nix,
            fake_docker,
        );

        let image = runner.prepare_dev_shell_image().unwrap();

        assert_eq!(
            image.as_str(),
            "lazynix-docker-devshell:0123456789abcdfghijklmnpqrsvwxyz"
        );
        let log = fs::read_to_string(log_file).unwrap();
        assert!(log.contains("image inspect"));
        assert!(!log.contains("load -i"));
    }

    #[test]
    fn loads_and_tags_tarball_on_cache_miss() {
        let dir = setup_workspace_with_flake();
        let log_file = dir.path().join("docker.log");
        let fake_nix =
            SubprocessExecutable::inline_shell_script(&format!("echo '{STORE_TARBALL}'"));
        let fake_docker = SubprocessExecutable::inline_shell_script(&format!(
            r#"
echo "$*" >> '{}'
if [ "$1" = "info" ]; then echo "27.0.0"; exit 0; fi
if [ "$1" = "image" ] && [ "$2" = "inspect" ]; then echo "Error: No such image" >&2; exit 1; fi
if [ "$1" = "load" ]; then echo "Loaded image: lazynix-docker-devshell:latest"; exit 0; fi
if [ "$1" = "tag" ]; then exit 0; fi
exit 1
"#,
            log_file.display()
        ));
        let runner = SubprocessDockerContainerRunner::with_executables(
            WorkspacePaths::new(dir.path()),
            fake_nix,
            fake_docker,
        );

        let image = runner.prepare_dev_shell_image().unwrap();

        assert_eq!(
            image.as_str(),
            "lazynix-docker-devshell:0123456789abcdfghijklmnpqrsvwxyz"
        );
        let log = fs::read_to_string(log_file).unwrap();
        assert!(log.contains(&format!("load -i {STORE_TARBALL}")));
        assert!(log.contains(
            "tag lazynix-docker-devshell:latest lazynix-docker-devshell:0123456789abcdfghijklmnpqrsvwxyz"
        ));
    }

    #[test]
    fn reports_load_and_tag_failures_with_dedicated_errors() {
        let dir = setup_workspace_with_flake();
        let fake_nix =
            SubprocessExecutable::inline_shell_script(&format!("echo '{STORE_TARBALL}'"));
        let failing_load_docker = SubprocessExecutable::inline_shell_script(
            r#"
if [ "$1" = "info" ]; then exit 0; fi
if [ "$1" = "image" ]; then exit 1; fi
if [ "$1" = "load" ]; then echo "corrupt tar" >&2; exit 1; fi
exit 1
"#,
        );
        let load_runner = SubprocessDockerContainerRunner::with_executables(
            WorkspacePaths::new(dir.path()),
            fake_nix.clone(),
            failing_load_docker,
        );
        assert!(matches!(
            load_runner.prepare_dev_shell_image(),
            Err(DockerExecutionError::DockerImageLoadFailed(msg)) if msg == "corrupt tar"
        ));

        let failing_tag_docker = SubprocessExecutable::inline_shell_script(
            r#"
if [ "$1" = "info" ]; then exit 0; fi
if [ "$1" = "image" ]; then exit 1; fi
if [ "$1" = "load" ]; then echo "Loaded image: lazynix-docker-devshell:latest"; exit 0; fi
if [ "$1" = "tag" ]; then echo "tag refused" >&2; exit 1; fi
exit 1
"#,
        );
        let tag_runner = SubprocessDockerContainerRunner::with_executables(
            WorkspacePaths::new(dir.path()),
            fake_nix,
            failing_tag_docker,
        );
        assert!(matches!(
            tag_runner.prepare_dev_shell_image(),
            Err(DockerExecutionError::DockerImageTagFailed(msg)) if msg == "tag refused"
        ));
    }

    #[test]
    fn classifies_darwin_linux_builder_error_from_nix_build() {
        let dir = setup_workspace_with_flake();
        let fake_nix = SubprocessExecutable::inline_shell_script(
            "echo \"error: a 'aarch64-linux' with features {} is required to build '/nix/store/x.drv', but I am a 'aarch64-darwin'\" >&2; exit 1",
        );
        let fake_docker = SubprocessExecutable::inline_shell_script("exit 0");
        let runner = SubprocessDockerContainerRunner::with_executables(
            WorkspacePaths::new(dir.path()),
            fake_nix,
            fake_docker,
        );

        let result = runner.prepare_dev_shell_image();

        assert!(matches!(
            result,
            Err(DockerExecutionError::LinuxBuilderRequiredForDarwin(_))
        ));
    }

    #[test]
    fn executes_all_four_container_modes_and_propagates_exit_codes() {
        let dir = setup_workspace_with_flake();
        let log_file = dir.path().join("run.log");
        let fake_docker = SubprocessExecutable::inline_shell_script(&format!(
            r#"
echo "$*" >> '{}'
case "$*" in
  *fail_me*) exit 19 ;;
  *) exit 0 ;;
esac
"#,
            log_file.display()
        ));
        let runner = SubprocessDockerContainerRunner::with_executables(
            WorkspacePaths::new(dir.path()),
            SubprocessExecutable::binary("nix"),
            fake_docker,
        );
        let image: DockerImageReference = "lazynix-docker-devshell:hash123".parse().unwrap();
        let cfg = DockerContainerConfig::default();
        let resolved = ResolvedDockerRuntimeOptions::default();

        runner
            .enter_interactive_shell(&image, &cfg, &resolved)
            .unwrap();
        assert_eq!(
            runner
                .execute_command(&image, &cfg, &resolved, &["echo".into(), "ok".into()])
                .unwrap(),
            0
        );
        assert_eq!(
            runner
                .execute_command(&image, &cfg, &resolved, &["fail_me".into()])
                .unwrap(),
            19
        );
        assert_eq!(
            runner.execute_test_suite(&image, &cfg, &resolved).unwrap(),
            0
        );
        assert_eq!(
            runner
                .execute_sequential_task(
                    &image,
                    &cfg,
                    &resolved,
                    &["echo a".into(), "echo b".into()]
                )
                .unwrap(),
            0
        );

        let failing_shell_docker = SubprocessExecutable::inline_shell_script("exit 23");
        let failing_shell_runner = SubprocessDockerContainerRunner::with_executables(
            WorkspacePaths::new(dir.path()),
            SubprocessExecutable::binary("nix"),
            failing_shell_docker,
        );
        assert!(matches!(
            failing_shell_runner.enter_interactive_shell(&image, &cfg, &resolved),
            Err(DockerExecutionError::ContainerNonZeroExit(23))
        ));

        let log = fs::read_to_string(log_file).unwrap();
        assert!(log.contains("--init"));
        assert!(log.contains("--mount type=bind,source="));
        assert!(log.contains("LAZYNIX_TEST_MODE=1"));
        assert!(log.contains("echo a && echo b"));
    }

    #[test]
    fn resolves_host_user_pass_env_and_volumes_with_diagnostics() {
        let dir = setup_workspace_with_flake();
        let home_dir = TempDir::new().unwrap();
        let local_data = dir.path().join("local-data");
        fs::create_dir(&local_data).unwrap();
        let gitconfig = home_dir.path().join(".gitconfig");
        fs::write(&gitconfig, "[user]\nname = dev\n").unwrap();

        let cfg: DockerContainerConfig = serde_yaml::from_str(
            r#"
user: host
passEnv:
  - PRESENT_VAR
  - MISSING_VAR
  - PRESENT_VAR
volumes:
  - type: volume
    source: uv-cache
    target: /home/lazynix/.cache/uv
  - type: bind
    source: ./local-data
    target: /data/local
  - type: bind
    source: ~/.gitconfig
    target: /home/lazynix/.gitconfig
    readonly: true
  - type: bind
    source: ~/.missing-optional
    target: /home/lazynix/.missing
    optional: true
"#,
        )
        .unwrap();

        let runner = SubprocessDockerContainerRunner::new(WorkspacePaths::new(dir.path()));
        let resolved = runner
            .resolve_runtime_options_with_host_context(
                &cfg,
                Some(home_dir.path()),
                |name| name == "PRESENT_VAR",
                || Ok((1000, 1000)),
            )
            .unwrap();

        assert_eq!(
            resolved.user,
            ResolvedDockerUser::Numeric {
                uid: 1000,
                gid: 1000
            }
        );
        assert_eq!(
            resolved
                .pass_env
                .iter()
                .map(|v| v.as_str())
                .collect::<Vec<_>>(),
            vec!["PRESENT_VAR"]
        );
        assert_eq!(resolved.volumes.len(), 3);
        assert!(matches!(
            &resolved.volumes[0],
            ResolvedDockerVolumeMount::Volume { source, target, readonly: false }
                if source.as_str() == "uv-cache" && target.as_str() == "/home/lazynix/.cache/uv"
        ));
        assert!(matches!(
            &resolved.volumes[1],
            ResolvedDockerVolumeMount::Bind { host_absolute_path, target, readonly: false }
                if host_absolute_path == fs::canonicalize(&local_data).unwrap().to_str().unwrap()
                    && target.as_str() == "/data/local"
        ));
        assert!(matches!(
            &resolved.volumes[2],
            ResolvedDockerVolumeMount::Bind { host_absolute_path, target, readonly: true }
                if host_absolute_path == fs::canonicalize(&gitconfig).unwrap().to_str().unwrap()
                    && target.as_str() == "/home/lazynix/.gitconfig"
        ));
        assert_eq!(
            resolved.diagnostics,
            vec![
                Diagnostic::DockerMissingPassEnv("MISSING_VAR".to_string()),
                Diagnostic::DockerOptionalBindMountSkipped {
                    source: "~/.missing-optional".to_string(),
                    target: "/home/lazynix/.missing".to_string(),
                },
            ]
        );
    }

    fn hidden(paths: &[&str]) -> Vec<DockerHiddenPath> {
        paths.iter().map(|path| path.parse().unwrap()).collect()
    }

    #[test]
    fn resolves_hidden_paths_dropping_nested_entries_and_reporting_missing_ones() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join(".env"), "A=1").unwrap();
        fs::create_dir(dir.path().join("secrets")).unwrap();
        fs::write(dir.path().join("secrets/k.pem"), "key").unwrap();

        let (resolved, diagnostics) = resolve_hidden_paths(
            &hidden(&["secrets/k.pem", "secrets", ".env", "./.env", "missing"]),
            dir.path(),
        )
        .unwrap();

        assert_eq!(
            resolved,
            vec![
                ResolvedDockerHiddenPath::File(".env".to_string()),
                ResolvedDockerHiddenPath::Directory("secrets".to_string()),
            ]
        );
        assert_eq!(
            diagnostics,
            vec![Diagnostic::DockerHiddenPathNotFound("missing".to_string())]
        );
    }

    #[cfg(unix)]
    #[test]
    fn hides_symlink_destination_and_ignores_links_leaving_the_workspace() {
        use std::os::unix::fs::symlink;

        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        fs::write(dir.path().join("real.env"), "A=1").unwrap();
        symlink("real.env", dir.path().join(".env")).unwrap();
        symlink(outside.path(), dir.path().join("external")).unwrap();
        symlink(".", dir.path().join("self")).unwrap();

        let (resolved, diagnostics) =
            resolve_hidden_paths(&hidden(&[".env", "external"]), dir.path()).unwrap();

        assert_eq!(
            resolved,
            vec![ResolvedDockerHiddenPath::File("real.env".to_string())]
        );
        assert!(diagnostics.is_empty());
        assert!(matches!(
            resolve_hidden_paths(&hidden(&["self"]), dir.path()),
            Err(DockerExecutionError::HiddenPathResolutionFailed { .. })
        ));
    }

    #[test]
    fn errors_when_required_bind_mount_source_or_home_is_missing() {
        let dir = setup_workspace_with_flake();
        let runner = SubprocessDockerContainerRunner::new(WorkspacePaths::new(dir.path()));

        let missing_required: DockerContainerConfig = serde_yaml::from_str(
            r#"
volumes:
  - type: bind
    source: ./does-not-exist
    target: /data
"#,
        )
        .unwrap();
        assert!(matches!(
            runner.resolve_runtime_options_with_host_context(
                &missing_required,
                None,
                |_| false,
                || Ok((1000, 1000)),
            ),
            Err(DockerExecutionError::BindMountSourceNotFound { host_source, .. })
                if host_source == "./does-not-exist"
        ));

        let missing_home: DockerContainerConfig = serde_yaml::from_str(
            r#"
volumes:
  - type: bind
    source: ~/.gitconfig
    target: /home/lazynix/.gitconfig
    optional: true
"#,
        )
        .unwrap();
        assert!(matches!(
            runner.resolve_runtime_options_with_host_context(
                &missing_home,
                None,
                |_| false,
                || Ok((1000, 1000)),
            ),
            Err(DockerExecutionError::HomeDirectoryNotSet(src)) if src == "~/.gitconfig"
        ));
    }
}
