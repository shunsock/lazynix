//! Subprocess-backed [`DockerContainerRunner`].
//!
//! All pure decisions (store-hash cache tag derivation, `docker load`
//! output parsing, error classification, and `docker run` argument
//! assembly) live in `lnix_domain::service::docker_runtime`. This
//! adapter owns only the OS boundary: verifying `flake.nix` exists on
//! disk, spawning `nix` / `docker`, checking terminal descriptors, and
//! canonicalizing the host workspace path.

use std::fs;
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::process::Command;

use lnix_domain::interface::gateway::DockerContainerRunner;
use lnix_domain::{
    BuiltNixDockerArchive, DOCKER_FLAKE_PACKAGE_INSTALLABLE, DockerContainerCommandMode,
    DockerContainerConfig, DockerExecutionError, DockerImageReference, DockerRunInvocationPlan,
    build_docker_run_arguments, classify_docker_daemon_failure,
    classify_docker_image_build_failure, classify_docker_info_failure,
    parse_nix_docker_build_output, resolve_loaded_docker_image_reference,
};

use crate::paths::WorkspacePaths;
use crate::process::{Captured, run_capture_raw, run_inherit_status};

/// Concrete [`DockerContainerRunner`] invoking `nix` and `docker`
/// subprocesses anchored to [`WorkspacePaths`].
pub struct SubprocessDockerContainerRunner {
    paths: WorkspacePaths,
    nix_program: PathBuf,
    docker_program: PathBuf,
}

impl SubprocessDockerContainerRunner {
    pub fn new(paths: WorkspacePaths) -> Self {
        Self {
            paths,
            nix_program: PathBuf::from("nix"),
            docker_program: PathBuf::from("docker"),
        }
    }

    #[cfg(test)]
    fn with_programs(paths: WorkspacePaths, nix_program: PathBuf, docker_program: PathBuf) -> Self {
        Self {
            paths,
            nix_program,
            docker_program,
        }
    }

    fn nix_command(&self) -> Command {
        let mut command = Command::new(&self.nix_program);
        command.current_dir(self.paths.config_dir());
        command
    }

    fn docker_command(&self) -> Command {
        Command::new(&self.docker_program)
    }

    fn capture_nix(&self, command: Command) -> Result<Captured, DockerExecutionError> {
        let output = run_capture_raw(command)?;
        Ok(Captured {
            success: output.status.success(),
            exit_code: output.status.code(),
            stdout: String::from_utf8(output.stdout)?,
            stderr: String::from_utf8(output.stderr)?,
        })
    }

    fn capture_docker(&self, command: Command) -> Result<Captured, DockerExecutionError> {
        let output = run_capture_raw(command).map_err(map_docker_spawn_error)?;
        Ok(Captured {
            success: output.status.success(),
            exit_code: output.status.code(),
            stdout: String::from_utf8(output.stdout)?,
            stderr: String::from_utf8(output.stderr)?,
        })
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

    fn run_container_with_mode(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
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

fn map_docker_spawn_error(err: io::Error) -> DockerExecutionError {
    if err.kind() == io::ErrorKind::NotFound {
        DockerExecutionError::DockerCliNotFound
    } else {
        DockerExecutionError::SubprocessSpawnFailed(err)
    }
}

impl DockerContainerRunner for SubprocessDockerContainerRunner {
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
    ) -> Result<(), DockerExecutionError> {
        match self.run_container_with_mode(
            image,
            docker_config,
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
        command_args: &[String],
    ) -> Result<i32, DockerExecutionError> {
        self.run_container_with_mode(
            image,
            docker_config,
            DockerContainerCommandMode::DirectCommand(command_args),
        )
    }

    fn execute_test_suite(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
    ) -> Result<i32, DockerExecutionError> {
        self.run_container_with_mode(image, docker_config, DockerContainerCommandMode::TestSuite)
    }

    fn execute_sequential_task(
        &self,
        image: &DockerImageReference,
        docker_config: &DockerContainerConfig,
        task_commands: &[String],
    ) -> Result<i32, DockerExecutionError> {
        self.run_container_with_mode(
            image,
            docker_config,
            DockerContainerCommandMode::SequentialTask(task_commands),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::TempDir;

    const STORE_TARBALL: &str =
        "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-lazynix-docker-devshell.tar.gz";

    fn setup_workspace_with_flake() -> TempDir {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("flake.nix"), "{}").unwrap();
        dir
    }

    fn write_executable_script(dir: &TempDir, filename: &str, body: &str) -> PathBuf {
        let path = dir.path().join(filename);
        {
            let mut file = fs::File::create(&path).unwrap();
            file.write_all(body.as_bytes()).unwrap();
            let mut perms = file.metadata().unwrap().permissions();
            perms.set_mode(0o755);
            file.set_permissions(perms).unwrap();
            file.sync_all().unwrap();
        }
        path
    }

    #[test]
    fn refuses_to_traverse_parent_directories_when_flake_file_is_missing() {
        let dir = TempDir::new().unwrap();
        let runner = SubprocessDockerContainerRunner::with_programs(
            WorkspacePaths::new(dir.path()),
            PathBuf::from("nix"),
            PathBuf::from("docker"),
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
        let runner = SubprocessDockerContainerRunner::with_programs(
            WorkspacePaths::new(dir.path()),
            PathBuf::from("nix"),
            dir.path().join("nonexistent-docker-binary"),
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
        let fake_nix = write_executable_script(
            &dir,
            "fake-nix",
            &format!("#!/bin/sh\ntouch '{}'\nexit 0\n", nix_marker.display()),
        );
        let fake_docker = write_executable_script(
            &dir,
            "fake-docker",
            "#!/bin/sh\necho 'Cannot connect to the Docker daemon' >&2\nexit 1\n",
        );
        let runner = SubprocessDockerContainerRunner::with_programs(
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
        let fake_nix = write_executable_script(&dir, "fake-nix", "#!/bin/sh\nexit 0\n");
        let fake_docker = write_executable_script(
            &dir,
            "fake-docker",
            "#!/bin/sh\necho 'permission denied while trying to connect to /var/run/docker.sock' >&2\nexit 1\n",
        );
        let runner = SubprocessDockerContainerRunner::with_programs(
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
        let fake_nix = write_executable_script(
            &dir,
            "fake-nix",
            &format!("#!/bin/sh\necho '{STORE_TARBALL}'\n"),
        );
        let fake_docker = write_executable_script(
            &dir,
            "fake-docker",
            &format!(
                "#!/bin/sh\necho \"$*\" >> '{}'\nexit 0\n",
                log_file.display()
            ),
        );
        let runner = SubprocessDockerContainerRunner::with_programs(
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
        let fake_nix = write_executable_script(
            &dir,
            "fake-nix",
            &format!("#!/bin/sh\necho '{STORE_TARBALL}'\n"),
        );
        let fake_docker = write_executable_script(
            &dir,
            "fake-docker",
            &format!(
                r#"#!/bin/sh
echo "$*" >> '{}'
if [ "$1" = "info" ]; then
  echo "27.0.0"
  exit 0
fi
if [ "$1" = "image" ] && [ "$2" = "inspect" ]; then
  echo "Error: No such image" >&2
  exit 1
fi
if [ "$1" = "load" ]; then
  echo "Loaded image: lazynix-docker-devshell:latest"
  exit 0
fi
if [ "$1" = "tag" ]; then
  exit 0
fi
exit 1
"#,
                log_file.display()
            ),
        );
        let runner = SubprocessDockerContainerRunner::with_programs(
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
        let fake_nix = write_executable_script(
            &dir,
            "fake-nix",
            &format!("#!/bin/sh\necho '{STORE_TARBALL}'\n"),
        );
        let failing_load_docker = write_executable_script(
            &dir,
            "fake-docker-load-fail",
            r#"#!/bin/sh
if [ "$1" = "info" ]; then exit 0; fi
if [ "$1" = "image" ]; then exit 1; fi
if [ "$1" = "load" ]; then echo "corrupt tar" >&2; exit 1; fi
exit 1
"#,
        );
        let load_runner = SubprocessDockerContainerRunner::with_programs(
            WorkspacePaths::new(dir.path()),
            fake_nix.clone(),
            failing_load_docker,
        );
        assert!(matches!(
            load_runner.prepare_dev_shell_image(),
            Err(DockerExecutionError::DockerImageLoadFailed(msg)) if msg == "corrupt tar"
        ));

        let failing_tag_docker = write_executable_script(
            &dir,
            "fake-docker-tag-fail",
            r#"#!/bin/sh
if [ "$1" = "info" ]; then exit 0; fi
if [ "$1" = "image" ]; then exit 1; fi
if [ "$1" = "load" ]; then echo "Loaded image: lazynix-docker-devshell:latest"; exit 0; fi
if [ "$1" = "tag" ]; then echo "tag refused" >&2; exit 1; fi
exit 1
"#,
        );
        let tag_runner = SubprocessDockerContainerRunner::with_programs(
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
        let fake_nix = write_executable_script(
            &dir,
            "fake-nix",
            "#!/bin/sh\necho \"error: a 'aarch64-linux' with features {} is required to build '/nix/store/x.drv', but I am a 'aarch64-darwin'\" >&2\nexit 1\n",
        );
        let fake_docker = write_executable_script(&dir, "fake-docker", "#!/bin/sh\nexit 0\n");
        let runner = SubprocessDockerContainerRunner::with_programs(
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
        let fake_docker = write_executable_script(
            &dir,
            "fake-docker-run",
            &format!(
                r#"#!/bin/sh
echo "$*" >> '{}'
case "$*" in
  *fail_me*) exit 19 ;;
  *) exit 0 ;;
esac
"#,
                log_file.display()
            ),
        );
        let runner = SubprocessDockerContainerRunner::with_programs(
            WorkspacePaths::new(dir.path()),
            PathBuf::from("nix"),
            fake_docker,
        );
        let image: DockerImageReference = "lazynix-docker-devshell:hash123".parse().unwrap();
        let cfg = DockerContainerConfig::default();

        runner.enter_interactive_shell(&image, &cfg).unwrap();
        assert_eq!(
            runner
                .execute_command(&image, &cfg, &["echo".into(), "ok".into()])
                .unwrap(),
            0
        );
        assert_eq!(
            runner
                .execute_command(&image, &cfg, &["fail_me".into()])
                .unwrap(),
            19
        );
        assert_eq!(runner.execute_test_suite(&image, &cfg).unwrap(), 0);
        assert_eq!(
            runner
                .execute_sequential_task(&image, &cfg, &["echo a".into(), "echo b".into()])
                .unwrap(),
            0
        );

        let failing_shell_docker =
            write_executable_script(&dir, "fake-docker-shell-fail", "#!/bin/sh\nexit 23\n");
        let failing_shell_runner = SubprocessDockerContainerRunner::with_programs(
            WorkspacePaths::new(dir.path()),
            PathBuf::from("nix"),
            failing_shell_docker,
        );
        assert!(matches!(
            failing_shell_runner.enter_interactive_shell(&image, &cfg),
            Err(DockerExecutionError::ContainerNonZeroExit(23))
        ));

        let log = fs::read_to_string(log_file).unwrap();
        assert!(log.contains("--init"));
        assert!(log.contains("--mount type=bind,source="));
        assert!(log.contains("LAZYNIX_TEST_MODE=1"));
        assert!(log.contains("echo a && echo b"));
    }
}
