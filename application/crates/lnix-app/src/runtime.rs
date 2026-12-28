//! Shared Docker runtime diagnostics and image-preparation helpers for use-cases.

use lnix_domain::{
    DevShellDefinition, DockerContainerConfig, DockerImageReference, ResolvedDockerRuntimeOptions,
    diagnose_docker_discarded_port_mappings, diagnose_docker_hidden_paths,
    diagnose_docker_host_bind_mounts, diagnose_docker_unmounted_host_paths,
};

use crate::deps::Deps;
use crate::error::ApplicationError;
use crate::event::UseCaseEvent;

/// Emits non-fatal diagnostics for host-bound `dotenv` / `shellAlias`
/// paths, discarded `docker.ports`, host-escaping `docker.volumes`
/// bind mounts, and files concealed by `docker.hiddenPaths` whenever the effective execution runtime is Docker.
pub(crate) fn emit_docker_runtime_diagnostics(deps: &Deps, config: &DevShellDefinition) {
    let diagnostics = diagnose_docker_unmounted_host_paths(config)
        .into_iter()
        .chain(diagnose_docker_discarded_port_mappings(config))
        .chain(diagnose_docker_host_bind_mounts(config))
        .chain(diagnose_docker_hidden_paths(config));
    for diagnostic in diagnostics {
        deps.reporter
            .report(&UseCaseEvent::ConfigDiagnostic(diagnostic.to_string()));
    }
}

/// Resolves host-dependent Docker runtime options (`docker.user: host`,
/// `docker.passEnv`, `docker.volumes` bind paths, and
/// `docker.hiddenPaths`) and reports any
/// non-fatal diagnostics (missing `passEnv` variables, skipped optional
/// bind mounts) before image preparation.
pub(crate) fn resolve_docker_runtime_options_with_events(
    deps: &Deps,
    docker_config: &DockerContainerConfig,
) -> Result<ResolvedDockerRuntimeOptions, ApplicationError> {
    let resolved = deps
        .docker_container_runner
        .resolve_runtime_options(docker_config)?;
    for diagnostic in &resolved.diagnostics {
        deps.reporter
            .report(&UseCaseEvent::ConfigDiagnostic(diagnostic.to_string()));
    }
    Ok(resolved)
}

/// Builds/loads the `.#docker` image through [`Deps::docker_container_runner`],
/// emitting the paired progress and completion [`UseCaseEvent`]s.
pub(crate) fn prepare_docker_image_with_events(
    deps: &Deps,
) -> Result<DockerImageReference, ApplicationError> {
    deps.reporter.report(&UseCaseEvent::PreparingDockerImage);
    let image = deps.docker_container_runner.prepare_dev_shell_image()?;
    deps.reporter.report(&UseCaseEvent::DockerImagePrepared {
        image_reference: image.clone(),
    });
    Ok(image)
}
