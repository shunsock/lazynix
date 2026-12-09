//! Shared Docker runtime diagnostics and image-preparation helpers for use-cases.

pub use lnix_domain::{DevShellRuntimeOverride, resolve_effective_dev_shell_runtime};

use lnix_domain::{DevShellDefinition, DockerImageReference, diagnose_docker_unmounted_host_paths};

use crate::deps::Deps;
use crate::error::ApplicationError;
use crate::event::UseCaseEvent;

/// Emits non-fatal diagnostics for host-bound `dotenv` / `shellAlias`
/// paths whenever the effective execution runtime is Docker.
pub(crate) fn emit_docker_runtime_diagnostics(deps: &Deps, config: &DevShellDefinition) {
    for diagnostic in diagnose_docker_unmounted_host_paths(config) {
        deps.reporter
            .report(&UseCaseEvent::ConfigDiagnostic(diagnostic.to_string()));
    }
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
