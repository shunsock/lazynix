//! Shared flake-generation pipeline used by `develop`, `test`, and `run`.
//!
//! These use-cases all read and validate the config, resolve pinned
//! versions, and render `flake.nix`. That common prefix lives here so
//! each use-case only adds its own tail (entering the shell, running
//! tests, executing a command).

use lnix_domain::{
    DevShellDefinition, DevShellRuntimeOverride, GitTrackOutcome, SelectedRuntime, render_flake,
};

use crate::deps::Deps;
use crate::error::ApplicationError;
use crate::event::UseCaseEvent;

/// A validated config together with the optional registry overrides
/// that settings supplied, ready to be rendered into a flake.
pub(crate) struct LoadedConfig {
    pub(crate) config: DevShellDefinition,
    override_stable_url: Option<String>,
    override_unstable_url: Option<String>,
}

/// A config that was read and validated but whose pinned entries are not
/// resolved yet. Callers can act on it (e.g. select the runtime) before
/// any resolver call is made.
struct ValidatedConfig {
    config: DevShellDefinition,
    override_stable_url: Option<String>,
    override_unstable_url: Option<String>,
}

/// Reads, validates, and resolves the config — everything needed before
/// rendering, but without writing `flake.nix` yet.
pub(crate) fn load_config(deps: &Deps) -> Result<LoadedConfig, ApplicationError> {
    resolve_pinned(deps, read_validated_config(deps)?)
}

/// Reads and validates the config, selects the runtime, and only then
/// resolves pinned packages.
///
/// Selection happens before pinned resolution so that the execution
/// target is decided before any external lookup or file write.
pub(crate) fn load_config_with_runtime(
    deps: &Deps,
    runtime_override: Option<DevShellRuntimeOverride>,
) -> Result<(LoadedConfig, SelectedRuntime), ApplicationError> {
    let validated = read_validated_config(deps)?;
    let selected_runtime = validated
        .config
        .dev_shell
        .select_runtime(runtime_override)?;
    Ok((resolve_pinned(deps, validated)?, selected_runtime))
}

/// First stage of [`load_config`]: reads settings and config, reports
/// diagnostics, and checks dotenv files. Never contacts the resolver.
fn read_validated_config(deps: &Deps) -> Result<ValidatedConfig, ApplicationError> {
    let settings = deps.repo.read_settings()?;
    let (override_stable_url, override_unstable_url) = match settings {
        Some(s) => (
            s.override_stable_package
                .map(|url| url.as_str().to_string()),
            s.override_unstable_package
                .map(|url| url.as_str().to_string()),
        ),
        None => (None, None),
    };

    deps.reporter.report(&UseCaseEvent::ReadingConfig);
    let config = deps.repo.read_config()?;

    deps.reporter.report(&UseCaseEvent::ValidatingConfig);
    for diagnostic in
        lnix_domain::validate_config(&config).map_err(lnix_domain::ConfigError::from)?
    {
        deps.reporter
            .report(&UseCaseEvent::ConfigDiagnostic(diagnostic.to_string()));
    }
    validate_env_files(deps, &config)?;

    Ok(ValidatedConfig {
        config,
        override_stable_url,
        override_unstable_url,
    })
}

/// Second stage of [`load_config`]: resolves pinned packages.
fn resolve_pinned(
    deps: &Deps,
    validated: ValidatedConfig,
) -> Result<LoadedConfig, ApplicationError> {
    let ValidatedConfig {
        mut config,
        override_stable_url,
        override_unstable_url,
    } = validated;
    resolve_pinned_packages(deps, &mut config)?;
    Ok(LoadedConfig {
        config,
        override_stable_url,
        override_unstable_url,
    })
}

/// Fails when a required dotenv file referenced by the config does not
/// exist. Entries marked `optional: true` are skipped instead, so a
/// gitignored file (e.g. `.env.local`) can be absent on a fresh clone.
fn validate_env_files(deps: &Deps, config: &DevShellDefinition) -> Result<(), ApplicationError> {
    let Some(env) = &config.dev_shell.env else {
        return Ok(());
    };
    for entry in &env.dotenv {
        if entry.is_optional() {
            continue;
        }
        if !deps.env.exists(entry.path()) {
            return Err(
                lnix_domain::ConfigError::DotenvFileNotFound(entry.path().to_string()).into(),
            );
        }
    }
    Ok(())
}

/// Populates each pinned entry with its resolved `(commit, attr)`,
/// preferring the rendered `flake.nix` as the source of truth and
/// falling back to the version resolver for cache misses. Never
/// rewrites `lazynix.yaml`; the generated `flake.nix` and `flake.lock`
/// are the durable record.
// NOTE: a mid-loop resolver error leaves the caller's config partly
// mutated; safe today because resolve_pinned aborts on that error.
fn resolve_pinned_packages(
    deps: &Deps,
    config: &mut DevShellDefinition,
) -> Result<(), ApplicationError> {
    let pinned_keys: Vec<_> = config
        .dev_shell
        .package
        .pinned
        .iter()
        .map(|entry| (entry.name.clone(), entry.version.clone()))
        .collect();
    let mut cached = deps.flake_reader.read_pinned_inputs(&pinned_keys)?;
    let entries = config.dev_shell.package.pinned.iter_mut();
    for (entry, key) in entries.zip(pinned_keys) {
        if let Some(resolution) = cached.remove(&key) {
            entry.resolved_commit = Some(resolution.commit.to_string());
            entry.resolved_attr = Some(resolution.attr);
            continue;
        }
        deps.reporter.report(&UseCaseEvent::ResolvingPinned {
            name: entry.name.clone(),
            version: entry.version.clone(),
        });
        let resolved = deps.resolver.resolve(&entry.name, &entry.version)?;
        entry.resolved_commit = Some(resolved.commit.to_string());
        entry.resolved_attr = Some(resolved.attr);
    }
    Ok(())
}

/// Renders the loaded config and persists it as `flake.nix`.
pub(crate) fn write_flake(deps: &Deps, loaded: &LoadedConfig) -> Result<(), ApplicationError> {
    deps.reporter.report(&UseCaseEvent::GeneratingFlake);
    let contents = render_flake(
        &loaded.config,
        loaded.override_stable_url.as_deref(),
        loaded.override_unstable_url.as_deref(),
    );
    deps.flake_writer.write_flake(&contents)?;
    deps.reporter.report(&UseCaseEvent::FlakeGenerated);
    track_generated_flake_with_git(deps);
    Ok(())
}

/// A fresh `git init` repository has no tracked files, so Nix refuses
/// to read the `flake.nix` lazynix just wrote ("is not tracked by
/// Git"). `git add --intent-to-add` makes it visible without staging
/// content or requiring the user to run `git add` themselves.
pub(crate) fn track_generated_flake_with_git(deps: &Deps) {
    if let GitTrackOutcome::Tracked(paths) = deps.git_working_tree.track_generated_flake() {
        deps.reporter
            .report(&UseCaseEvent::GitIntentToAddApplied { paths });
    }
}

/// Renders the loaded config and compares it against the `flake.nix`
/// already on disk, without writing anything.
///
/// Returns exit code `0` when the rendered output matches the file
/// byte-for-byte, and `1` when the file is missing or out of date —
/// the shape `lnix generate --check` needs to fail a CI job when
/// `lazynix.yaml` was edited but `flake.nix` was not regenerated.
pub(crate) fn check_flake(deps: &Deps, loaded: &LoadedConfig) -> Result<i32, ApplicationError> {
    let rendered = render_flake(
        &loaded.config,
        loaded.override_stable_url.as_deref(),
        loaded.override_unstable_url.as_deref(),
    );
    match deps.flake_reader.read_raw()? {
        None => {
            deps.reporter.report(&UseCaseEvent::FlakeCheckMissing);
            Ok(1)
        }
        Some(existing) if existing == rendered => {
            deps.reporter.report(&UseCaseEvent::FlakeCheckUpToDate);
            Ok(0)
        }
        Some(existing) => {
            let diff = lnix_domain::summarize_line_diff(&rendered, &existing);
            deps.reporter
                .report(&UseCaseEvent::FlakeCheckOutOfDate { diff });
            Ok(1)
        }
    }
}

/// Updates `flake.lock` when requested, or reports that it was skipped.
pub(crate) fn maybe_update_lock(deps: &Deps, update_lock: bool) -> Result<(), ApplicationError> {
    if update_lock {
        deps.reporter.report(&UseCaseEvent::UpdatingLock);
        deps.nix.flake_update()?;
        deps.reporter.report(&UseCaseEvent::LockUpdated);
    } else {
        deps.reporter.report(&UseCaseEvent::LockUpdateSkipped);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mocks::*;
    use lnix_domain::GitTrackOutcome;
    use lnix_domain::interface::persistence::{
        ConfigRepository, PinnedResolution, PinnedResolutions,
    };
    use std::collections::HashMap;

    const CACHED_SHA: &str = "5ed62751abf1dac19bf39d6ff8c07c8c37e81e0e";
    const RESOLVED_SHA: &str = "e607cb51abf1dac19bf39d6ff8c07c8c37e81e0e";
    const OVERRIDDEN_SHA: &str = "deafdeafdeafdeafdeafdeafdeafdeafdeafdeaf";

    fn config_with_pinned(entries: &[(&str, &str)]) -> DevShellDefinition {
        let mut yaml = String::from(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable: []\n    pinned:\n",
        );
        for (name, version) in entries {
            yaml.push_str(&format!(
                "      - name: {}\n        version: \"{}\"\n",
                name, version
            ));
        }
        config_from_yaml(&yaml)
    }

    #[test]
    fn read_validated_config_defers_pinned_resolution_to_resolve_pinned() {
        let m = Mocks::with_config(config_with_pinned(&[("go", "1.21.13")]))
            .with_flake_reader(MockFlakeReader::empty());

        let validated = read_validated_config(&m.deps()).unwrap();

        assert!(m.resolver.resolve_calls().is_empty());
        assert!(
            validated.config.dev_shell.package.pinned[0]
                .resolved_commit
                .is_none()
        );

        let loaded = resolve_pinned(&m.deps(), validated).unwrap();

        assert_eq!(m.resolver.resolve_calls().len(), 1);
        assert_eq!(
            loaded.config.dev_shell.package.pinned[0]
                .resolved_commit
                .as_deref(),
            Some(RESOLVED_SHA)
        );
    }

    fn resolutions_from(entries: &[(&str, &str, &str, &str)]) -> PinnedResolutions {
        let mut inputs: PinnedResolutions = HashMap::new();
        for (name, version, commit, attr) in entries {
            inputs.insert(
                (name.parse().unwrap(), version.parse().unwrap()),
                PinnedResolution {
                    commit: commit.parse().unwrap(),
                    attr: (*attr).to_string(),
                },
            );
        }
        inputs
    }

    #[test]
    fn hyphen_in_version_cache_hit_skips_resolver() {
        let m = Mocks::with_config(config_with_pinned(&[("go", "1.0.0-rc1")])).with_flake_reader(
            MockFlakeReader::new(resolutions_from(&[(
                "go",
                "1.0.0-rc1",
                CACHED_SHA,
                "go_1_21",
            )])),
        );
        let mut config = m.repo.read_config().unwrap();

        resolve_pinned_packages(&m.deps(), &mut config).unwrap();

        assert!(m.resolver.resolve_calls().is_empty());
        assert!(m.reporter.events().is_empty());
        let pinned = &config.dev_shell.package.pinned[0];
        assert_eq!(pinned.resolved_commit.as_deref(), Some(CACHED_SHA));
        assert_eq!(pinned.resolved_attr.as_deref(), Some("go_1_21"));
    }

    #[test]
    fn cache_miss_calls_resolver() {
        let m = Mocks::with_config(config_with_pinned(&[("go", "1.21.13")]))
            .with_flake_reader(MockFlakeReader::empty());
        let mut config = m.repo.read_config().unwrap();

        resolve_pinned_packages(&m.deps(), &mut config).unwrap();

        assert_eq!(m.resolver.resolve_calls(), vec!["go".to_string()]);
        let pinned = &config.dev_shell.package.pinned[0];
        assert_eq!(pinned.resolved_commit.as_deref(), Some(RESOLVED_SHA));
        assert_eq!(pinned.resolved_attr.as_deref(), Some("go_1_21"));
    }

    #[test]
    fn no_pinned_entries_no_resolver_calls() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable: []\n",
        ));
        let mut config = m.repo.read_config().unwrap();

        resolve_pinned_packages(&m.deps(), &mut config).unwrap();

        assert!(m.resolver.resolve_calls().is_empty());
    }

    #[test]
    fn flake_reader_error_propagates_as_application_error() {
        let m = Mocks::with_config(config_with_pinned(&[("go", "1.21.13")]))
            .with_failing_flake_reader();
        let mut config = m.repo.read_config().unwrap();

        let result = resolve_pinned_packages(&m.deps(), &mut config);

        assert!(matches!(
            result,
            Err(ApplicationError::Flake(lnix_domain::FlakeError::Read(_)))
        ));
        assert!(m.resolver.resolve_calls().is_empty());
    }

    #[test]
    fn already_resolved_inline_still_uses_cache() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable: []\n    pinned:\n      - name: go\n        version: \"1.21.13\"\n        resolvedCommit: OLD\n        resolvedAttr: OLD\n",
        ))
        .with_flake_reader(MockFlakeReader::new(resolutions_from(&[(
            "go",
            "1.21.13",
            OVERRIDDEN_SHA,
            "NEW_ATTR",
        )])));
        let mut config = m.repo.read_config().unwrap();

        resolve_pinned_packages(&m.deps(), &mut config).unwrap();

        assert!(m.resolver.resolve_calls().is_empty());
        let pinned = &config.dev_shell.package.pinned[0];
        assert_eq!(pinned.resolved_commit.as_deref(), Some(OVERRIDDEN_SHA));
        assert_eq!(pinned.resolved_attr.as_deref(), Some("NEW_ATTR"));
    }

    #[test]
    fn partial_cache_only_resolves_missing() {
        let m = Mocks::with_config(config_with_pinned(&[("go", "1.21.13"), ("rust", "1.70.0")]))
            .with_flake_reader(MockFlakeReader::new(resolutions_from(&[(
                "go",
                "1.21.13",
                CACHED_SHA,
                "go_1_21_cached",
            )])));
        let mut config = m.repo.read_config().unwrap();

        resolve_pinned_packages(&m.deps(), &mut config).unwrap();

        assert_eq!(m.resolver.resolve_calls(), vec!["rust".to_string()]);
        let go = &config.dev_shell.package.pinned[0];
        assert_eq!(go.resolved_commit.as_deref(), Some(CACHED_SHA));
        assert_eq!(go.resolved_attr.as_deref(), Some("go_1_21_cached"));
        let rust = &config.dev_shell.package.pinned[1];
        assert_eq!(rust.resolved_commit.as_deref(), Some(RESOLVED_SHA));
        assert_eq!(rust.resolved_attr.as_deref(), Some("go_1_21"));
    }

    #[test]
    fn write_flake_reports_nothing_when_git_tracking_is_skipped() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        ));
        let loaded = LoadedConfig {
            config: m.repo.read_config().unwrap(),
            override_stable_url: None,
            override_unstable_url: None,
        };

        write_flake(&m.deps(), &loaded).unwrap();

        assert_eq!(m.git_working_tree.calls(), 1);
        assert!(
            !m.reporter
                .events()
                .iter()
                .any(|e| matches!(e, UseCaseEvent::GitIntentToAddApplied { .. }))
        );
    }

    #[test]
    fn write_flake_reports_git_intent_to_add_when_tracked() {
        let m = Mocks::with_config(config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        ))
        .with_git_track_outcome(GitTrackOutcome::Tracked(vec!["flake.nix".to_string()]));
        let loaded = LoadedConfig {
            config: m.repo.read_config().unwrap(),
            override_stable_url: None,
            override_unstable_url: None,
        };

        write_flake(&m.deps(), &loaded).unwrap();

        assert!(m.reporter.events().iter().any(|e| matches!(
            e,
            UseCaseEvent::GitIntentToAddApplied { paths }
            if paths == &vec!["flake.nix".to_string()]
        )));
    }

    #[test]
    fn passes_pinned_keys_matching_config_to_the_flake_reader() {
        let m = Mocks::with_config(config_with_pinned(&[("go", "1.21.13"), ("rust", "1.70.0")]));
        let mut config = m.repo.read_config().unwrap();

        resolve_pinned_packages(&m.deps(), &mut config).unwrap();

        let expected = vec![
            ("go".parse().unwrap(), "1.21.13".parse().unwrap()),
            ("rust".parse().unwrap(), "1.70.0".parse().unwrap()),
        ];
        assert_eq!(m.flake_reader.pinned_keys_calls(), vec![expected]);
    }

    fn loaded_from(config: DevShellDefinition) -> LoadedConfig {
        LoadedConfig {
            config,
            override_stable_url: None,
            override_unstable_url: None,
        }
    }

    #[test]
    fn check_flake_reports_up_to_date_and_returns_zero_when_identical() {
        let config = config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        );
        let rendered = render_flake(&config, None, None);
        let m = Mocks::with_config(config.clone())
            .with_flake_reader(MockFlakeReader::empty().with_raw(rendered));

        let code = check_flake(&m.deps(), &loaded_from(config)).unwrap();

        assert_eq!(code, 0);
        assert!(
            m.reporter
                .events()
                .contains(&UseCaseEvent::FlakeCheckUpToDate)
        );
    }

    #[test]
    fn check_flake_reports_missing_and_returns_one_when_no_flake_exists() {
        let config = config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        );
        let m = Mocks::with_config(config.clone()).with_flake_reader(MockFlakeReader::empty());

        let code = check_flake(&m.deps(), &loaded_from(config)).unwrap();

        assert_eq!(code, 1);
        assert!(
            m.reporter
                .events()
                .contains(&UseCaseEvent::FlakeCheckMissing)
        );
    }

    #[test]
    fn check_flake_reports_out_of_date_with_a_diff_and_returns_one() {
        let config = config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        );
        let m = Mocks::with_config(config.clone())
            .with_flake_reader(MockFlakeReader::empty().with_raw("stale contents\n"));

        let code = check_flake(&m.deps(), &loaded_from(config)).unwrap();

        assert_eq!(code, 1);
        let diff = m.reporter.events().into_iter().find_map(|e| match e {
            UseCaseEvent::FlakeCheckOutOfDate { diff } => Some(diff),
            _ => None,
        });
        assert!(diff.is_some_and(|d| !d.is_empty()));
    }

    #[test]
    fn check_flake_never_writes_the_flake_file() {
        let config = config_from_yaml(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        );
        let m = Mocks::with_config(config.clone())
            .with_flake_reader(MockFlakeReader::empty().with_raw("stale contents\n"));

        check_flake(&m.deps(), &loaded_from(config)).unwrap();

        assert!(m.flake_writer.written().is_none());
    }
}
