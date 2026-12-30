//! `lnix update` — regenerate `flake.nix` and update `flake.lock`
//! without entering the shell.

use crate::deps::Deps;
use crate::error::ApplicationError;
use crate::pipeline;

/// Regenerates `flake.nix` from `lazynix.yaml`, then runs
/// `nix flake update`.
///
/// `nix flake update` fails outright when `flake.nix` does not yet
/// exist (a fresh clone that never committed it, or a `lazynix.yaml`
/// edited before any other command ran). Regenerating first — the
/// same pipeline `generate`/`develop`/`run`/`test` share — makes
/// `update` work standalone instead of depending on one of those
/// commands having run first.
pub fn update(d: &Deps) -> Result<i32, ApplicationError> {
    let loaded = pipeline::load_config(d)?;
    pipeline::write_flake(d, &loaded)?;
    pipeline::maybe_update_lock(d, true)?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::UseCaseEvent;
    use crate::mocks::*;
    use lnix_domain::ConfigError;

    #[test]
    fn regenerates_the_flake_then_updates_the_lock_unconditionally() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        ));

        let code = update(&m.deps()).unwrap();

        assert_eq!(code, 0);
        assert!(m.flake_writer.written().unwrap().contains("bash"));
        assert_eq!(m.nix.flake_update_calls(), 1);
        assert!(
            m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::LockUpdated))
        );
    }

    #[test]
    fn missing_config_short_circuits_before_writing_flake_or_updating_lock() {
        let m = Mocks::with_missing_config();

        let result = update(&m.deps());

        assert!(matches!(
            result,
            Err(ApplicationError::Config(ConfigError::NotFound(_)))
        ));
        assert!(m.flake_writer.written().is_none());
        assert_eq!(m.nix.flake_update_calls(), 0);
    }

    #[test]
    fn resolves_pinned_packages_and_renders_them_before_updating() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n    pinned:\n      - name: go\n        version: \"1.21.13\"\n",
        ));

        update(&m.deps()).unwrap();

        let written = m
            .flake_writer
            .written()
            .expect("flake.nix should be written");
        assert!(written.contains("e607cb5"));
        assert!(written.contains("go_1_21"));
    }
}
