use std::collections::HashSet;

use crate::definition::dev_shell::DevShellDefinition;
use crate::definition::docker::DockerVolumeMount;
use crate::error::{Diagnostic, PinnedNameCollision, ValidationError};
use crate::service::flake::pinned::{binding_name, input_name};

/// Checks cross-field constraints that value objects cannot express.
///
/// Field-level invariants (package names, task names, env var names,
/// versions) are already guaranteed by the type system at this point.
///
/// Returns non-fatal findings as [`Diagnostic`] values instead of
/// printing them, so this function stays free of I/O; the caller
/// decides how to display them.
///
/// Runtime-specific diagnostics (such as host-bound paths that will not
/// be mounted in Docker) live in [`diagnose_docker_unmounted_host_paths`]
/// so `lnix generate` and `--nix` overrides do not emit false warnings.
pub fn validate_config(config: &DevShellDefinition) -> Result<Vec<Diagnostic>, ValidationError> {
    if let Some(tasks) = &config.dev_shell.task {
        for (task_name, task_def) in tasks {
            if task_def.commands.is_empty() {
                return Err(ValidationError::EmptyTaskCommands(
                    task_name.as_str().to_string(),
                ));
            }
        }
    }

    for entry in &config.dev_shell.package.pinned {
        if !entry.version.as_str().chars().all(is_allowed_version_char) {
            return Err(ValidationError::InvalidPinnedVersionCharacters {
                name: entry.name.as_str().to_string(),
                version: entry.version.as_str().to_string(),
            });
        }
    }

    reject_colliding_pinned_names(&config.dev_shell.package.pinned, input_name, |c| {
        ValidationError::PinnedInputNameCollision(Box::new(c))
    })?;
    reject_colliding_pinned_names(&config.dev_shell.package.pinned, binding_name, |c| {
        ValidationError::PinnedBindingNameCollision(Box::new(c))
    })?;

    let package = &config.dev_shell.package;
    reject_duplicate_package_names(package)?;
    reject_conflicting_docker_volumes(config)?;
    reject_docker_volumes_inside_hidden_paths(config)?;
    reject_reserved_docker_pass_env(config)?;

    let mut diagnostics = Vec::new();
    let has_no_packages =
        package.stable.is_empty() && package.unstable.is_empty() && package.pinned.is_empty();
    if has_no_packages {
        diagnostics.push(Diagnostic::NoPackages);
    }

    Ok(diagnostics)
}

/// Rejects package names declared more than once across `stable`,
/// `unstable`, and `pinned` (including twice within `pinned` under
/// different versions).
///
/// `buildInputs` ordering, not declaration intent, decides which
/// entry wins on `PATH` (see `render_build_inputs`), so a pinned
/// version could otherwise be silently shadowed by a channel package
/// of the same name.
///
/// Grouped through a `BTreeMap` keyed by name so the first reported
/// duplicate is deterministic (alphabetical).
fn reject_duplicate_package_names(package: &crate::Package) -> Result<(), ValidationError> {
    let mut by_name: std::collections::BTreeMap<String, Vec<String>> = Default::default();

    for entry in &package.stable {
        by_name
            .entry(entry.name.to_string())
            .or_default()
            .push("stable".to_string());
    }
    for entry in &package.unstable {
        by_name
            .entry(entry.name.to_string())
            .or_default()
            .push("unstable".to_string());
    }
    for entry in &package.pinned {
        by_name
            .entry(entry.name.to_string())
            .or_default()
            .push(format!("pinned@{}", entry.version));
    }

    match by_name
        .into_iter()
        .find(|(_, occurrences)| occurrences.len() > 1)
    {
        Some((name, occurrences)) => {
            Err(ValidationError::DuplicatePackageName { name, occurrences })
        }
        None => Ok(()),
    }
}

/// Rejects `docker.volumes` entries that target `docker.workdir` (which
/// is already bound to the project workspace) or duplicate another
/// entry's `target`.
fn reject_conflicting_docker_volumes(config: &DevShellDefinition) -> Result<(), ValidationError> {
    let Some(docker) = config.dev_shell.docker_config() else {
        return Ok(());
    };
    let workdir = docker.workdir.as_str();
    let mut seen_targets = HashSet::new();

    for mount in &docker.volumes {
        let target = mount.target().as_str();
        if target == workdir {
            return Err(ValidationError::DockerVolumeTargetConflictsWithWorkdir(
                target.to_string(),
            ));
        }
        if !seen_targets.insert(target) {
            return Err(ValidationError::DuplicateDockerVolumeTarget(
                target.to_string(),
            ));
        }
    }
    Ok(())
}

/// Rejects `docker.volumes` entries mounted at or beneath a
/// `docker.hiddenPaths` entry: Docker cannot create a mount point inside
/// the read-only mask, and the intent to hide and to expose conflict.
fn reject_docker_volumes_inside_hidden_paths(
    config: &DevShellDefinition,
) -> Result<(), ValidationError> {
    let Some(docker) = config.dev_shell.docker_config() else {
        return Ok(());
    };
    for mount in &docker.volumes {
        let target = mount.target().as_str();
        let Some(workspace_relative) = target
            .strip_prefix(docker.workdir.as_str())
            .and_then(|rest| rest.strip_prefix('/'))
        else {
            continue;
        };
        if let Some(hidden) = docker
            .hidden_paths
            .iter()
            .find(|hidden| hidden.covers(workspace_relative))
        {
            return Err(ValidationError::DockerVolumeTargetInsideHiddenPath {
                target: target.to_string(),
                hidden_path: hidden.as_str().to_string(),
            });
        }
    }
    Ok(())
}

/// Container environment variables owned by the image or by LazyNix's
/// `docker run` invocation. Forwarding the host value would break the
/// container: `-e NAME` from `passEnv` follows LazyNix's own `-e` flags
/// and overrides them, and host values of `PATH` / `*_SSL_CERT_FILE`
/// point at paths that do not exist inside the image.
const RESERVED_DOCKER_PASS_ENV_NAMES: &[&str] = &[
    "HOME",
    "PATH",
    "SSL_CERT_FILE",
    "NIX_SSL_CERT_FILE",
    "LAZYNIX_TEST_MODE",
];

/// Rejects `docker.passEnv` entries listed in
/// [`RESERVED_DOCKER_PASS_ENV_NAMES`].
fn reject_reserved_docker_pass_env(config: &DevShellDefinition) -> Result<(), ValidationError> {
    let Some(docker) = config.dev_shell.docker_config() else {
        return Ok(());
    };
    match docker
        .pass_env
        .iter()
        .find(|name| RESERVED_DOCKER_PASS_ENV_NAMES.contains(&name.as_str()))
    {
        Some(reserved) => Err(ValidationError::ReservedDockerPassEnv(
            reserved.as_str().to_string(),
        )),
        None => Ok(()),
    }
}

/// Finds `env.dotenv` and `shellAlias` entries that escape the project
/// workspace (`/` absolute paths, `~` / `$HOME` references, or relative
/// paths traversing above the workspace root via `..`) and therefore
/// will not be mounted inside an isolated Docker container.
pub fn diagnose_docker_unmounted_host_paths(config: &DevShellDefinition) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();

    if let Some(env) = &config.dev_shell.env {
        for entry in &env.dotenv {
            let path = entry.path();
            if path_escapes_project_workspace(path) {
                diagnostics.push(Diagnostic::DockerUnmountedDotenvPath(path.to_string()));
            }
        }
    }

    for path in &config.dev_shell.shell_alias {
        if path_escapes_project_workspace(path) {
            diagnostics.push(Diagnostic::DockerUnmountedShellAliasPath(path.clone()));
        }
    }

    diagnostics
}

/// Finds `env.dotenv` and `shellAlias` entries concealed by
/// `docker.hiddenPaths`, which the container therefore cannot load.
pub fn diagnose_docker_hidden_paths(config: &DevShellDefinition) -> Vec<Diagnostic> {
    let Some(docker) = config.dev_shell.docker_config() else {
        return Vec::new();
    };
    let is_hidden = |path: &str| docker.hidden_paths.iter().any(|hidden| hidden.covers(path));

    let dotenv = config
        .dev_shell
        .env
        .iter()
        .flat_map(|env| &env.dotenv)
        .map(|entry| entry.path())
        .filter(|path| is_hidden(path))
        .map(|path| Diagnostic::DockerHiddenDotenvPath(path.to_string()));
    let shell_alias = config
        .dev_shell
        .shell_alias
        .iter()
        .filter(|path| is_hidden(path))
        .map(|path| Diagnostic::DockerHiddenShellAliasPath(path.clone()));

    dotenv.chain(shell_alias).collect()
}

/// Finds `docker.ports` entries that Docker will silently discard
/// because `docker.network` is `none` or `host`.
///
/// Returns at most one diagnostic listing every configured mapping, so
/// the warning reads as a single misconfiguration rather than N.
pub fn diagnose_docker_discarded_port_mappings(config: &DevShellDefinition) -> Vec<Diagnostic> {
    let Some(docker) = config.dev_shell.docker_config() else {
        return Vec::new();
    };
    if docker.ports.is_empty() || !docker.network.discards_published_ports() {
        return Vec::new();
    }
    vec![Diagnostic::DockerPortsDiscardedByNetworkMode {
        network: docker.network.as_str().to_string(),
        ports: docker
            .ports
            .iter()
            .map(|port| port.as_str().to_string())
            .collect(),
    }]
}

/// Finds `docker.volumes` bind mounts whose host `source` points outside
/// the project workspace (`/` absolute paths, `~`/`~/` home references,
/// or `..` traversal) so the user receives a security and portability
/// warning before entering the container.
pub fn diagnose_docker_host_bind_mounts(config: &DevShellDefinition) -> Vec<Diagnostic> {
    let Some(docker) = config.dev_shell.docker_config() else {
        return Vec::new();
    };
    let mut diagnostics = Vec::new();
    for mount in &docker.volumes {
        if let DockerVolumeMount::Bind {
            source,
            target,
            readonly,
            ..
        } = mount
            && path_escapes_project_workspace(source.as_str())
        {
            diagnostics.push(Diagnostic::DockerBindMountOutsideWorkspace {
                source: source.as_str().to_string(),
                target: target.as_str().to_string(),
                readonly: *readonly,
            });
        }
    }
    diagnostics
}

fn path_escapes_project_workspace(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    if path.starts_with('/')
        || path == "~"
        || path.starts_with("~/")
        || path.starts_with("$HOME")
        || path.starts_with("${HOME}")
    {
        return true;
    }

    let mut depth: i32 = 0;
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                depth -= 1;
                if depth < 0 {
                    return true;
                }
            }
            _ => {
                depth += 1;
            }
        }
    }
    false
}

// CONSTRAINT: charset はエラー文言と同じ集合でなければならない。
// REASON: dot-to-hyphen 後も有効な Nix 識別子でなければならない。
fn is_allowed_version_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
}

// CONSTRAINT: 完全一致と接頭辞衝突の両方を拒否しなければならない。
// REASON: reader は名前で行照合するため、どちらも attr を誤割当させる。
// NOTE: sorting makes one adjacent-pairs scan enough for both,
// since '-'/'.' sort smallest among the allowed bytes.
fn reject_colliding_pinned_names(
    pinned: &[crate::PinnedPackageEntry],
    encode: impl Fn(&crate::PackageName, &crate::PackageVersion) -> String,
    make_error: impl Fn(PinnedNameCollision) -> ValidationError,
) -> Result<(), ValidationError> {
    let mut encoded: Vec<(&crate::PinnedPackageEntry, String)> = pinned
        .iter()
        .map(|entry| (entry, encode(&entry.name, &entry.version)))
        .collect();
    encoded.sort_by(|a, b| a.1.cmp(&b.1));

    for pair in encoded.windows(2) {
        let (first, first_encoded) = &pair[0];
        let (second, second_encoded) = &pair[1];
        let Some(collided) = colliding_name(first_encoded, second_encoded) else {
            continue;
        };
        return Err(make_error(PinnedNameCollision {
            first_name: first.name.as_str().to_string(),
            first_version: first.version.as_str().to_string(),
            second_name: second.name.as_str().to_string(),
            second_version: second.version.as_str().to_string(),
            encoded: collided,
        }));
    }
    Ok(())
}

/// Returns a description when `a` and `b` collide: either an exact
/// match, or the shorter being a proper prefix of the longer that is
/// immediately followed by `.` or `-`. For a prefix match, the result
/// is `"{shorter}+{rest}"`, so `longer == shorter` followed by `rest`.
/// Returns `None` when they neither match nor overlap this way.
fn colliding_name(a: &str, b: &str) -> Option<String> {
    if a == b {
        return Some(a.to_string());
    }
    let (shorter, longer) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let boundary = longer.as_bytes().get(shorter.len()).copied()?;
    let collides = longer.starts_with(shorter) && matches!(boundary, b'.' | b'-');
    collides.then(|| format!("{shorter}+{}", &longer[shorter.len()..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(yaml: &str) -> DevShellDefinition {
        serde_yaml::from_str(yaml).unwrap()
    }

    // NOTE: every test below only checks the Ok/Err shape, so these
    // two helpers carry that one shared assertion.
    fn assert_valid(config: &DevShellDefinition) {
        assert_eq!(validate_config(config).unwrap(), Vec::<Diagnostic>::new());
    }

    fn assert_rejects(config: &DevShellDefinition, expected: ValidationError) {
        assert_eq!(validate_config(config).unwrap_err(), expected);
    }

    #[test]
    fn accepts_config_with_valid_task() {
        let yaml = r#"devShell: {runtime: {nix: {}}, package: {stable: [{name: bash}]}, task: {sync: {commands: ["uv sync"]}}}"#;
        assert_valid(&parse(yaml));
    }

    #[test]
    fn reports_no_packages_as_diagnostic() {
        let config = parse(r#"devShell: {runtime: {nix: {}}, package: {stable: []}}"#);
        assert_eq!(
            validate_config(&config).unwrap(),
            vec![Diagnostic::NoPackages]
        );
    }

    #[test]
    fn reports_no_packages_as_diagnostic_when_package_section_is_omitted() {
        let config = parse(r#"devShell: {runtime: {nix: {}}, shellHook: ["echo hi"]}"#);
        assert_eq!(
            validate_config(&config).unwrap(),
            vec![Diagnostic::NoPackages]
        );
    }

    fn escape_yaml(v: &str) -> String {
        v.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    }

    fn pinned_yaml(entries: &[(&str, &str)]) -> String {
        let items = entries
            .iter()
            .map(|(n, v)| format!(r#"{{name: {n}, version: "{}"}}"#, escape_yaml(v)))
            .collect::<Vec<_>>()
            .join(", ");
        format!("devShell: {{runtime: {{nix: {{}}}}, package: {{pinned: [{items}]}}}}")
    }

    fn parse_pinned(entries: &[(&str, &str)]) -> DevShellDefinition {
        parse(&pinned_yaml(entries))
    }

    fn invalid_version(name: &str, version: &str) -> ValidationError {
        ValidationError::InvalidPinnedVersionCharacters {
            name: name.into(),
            version: version.into(),
        }
    }

    fn collision(
        fname: &str,
        fver: &str,
        sname: &str,
        sver: &str,
        encoded: &str,
    ) -> Box<PinnedNameCollision> {
        Box::new(PinnedNameCollision {
            first_name: fname.into(),
            first_version: fver.into(),
            second_name: sname.into(),
            second_version: sver.into(),
            encoded: encoded.into(),
        })
    }

    #[test]
    fn rejects_pinned_version_with_invalid_characters() {
        let cases = [("go", ">=1.20,<1.22"), ("go", "1.0\n\"evil\" = true;")];
        for (name, version) in cases {
            let config = parse_pinned(&[(name, version)]);
            assert_rejects(&config, invalid_version(name, version));
        }
    }

    #[test]
    fn rejects_colliding_pinned_entries() {
        let cases = [
            ("go", "1.2.3", "go", "1-2-3", "nixpkgs--go--1-2-3"),
            ("go", "1.21.13", "go", "1.21.13", "nixpkgs--go--1-21-13"),
        ];
        for (n1, v1, n2, v2, enc) in cases {
            let config = parse_pinned(&[(n1, v1), (n2, v2)]);
            let err = ValidationError::PinnedInputNameCollision(collision(n1, v1, n2, v2, enc));
            assert_rejects(&config, err);
        }
    }

    // NOTE: exact-match and prefix collisions both raise
    // PinnedBindingNameCollision, so one table covers both.
    #[test]
    fn rejects_colliding_pinned_binding_names() {
        let cases = [
            ("go", "1.21.13", "go-1", "21.13", "pinnedPkgs-go-1-21-13"),
            ("a", "b", "a-b.x", "0", "pinnedPkgs-a-b+.x-0"),
        ];
        for (n1, v1, n2, v2, enc) in cases {
            let config = parse_pinned(&[(n1, v1), (n2, v2)]);
            let err = ValidationError::PinnedBindingNameCollision(collision(n1, v1, n2, v2, enc));
            assert_rejects(&config, err);
        }
    }

    #[test]
    fn accepts_valid_pinned_configs() {
        assert_valid(&parse_pinned(&[(
            "dotnet-sdk_11",
            "11.0.100-preview.7.26381.103",
        )]));
        assert_valid(&parse_pinned(&[("go", "1.21.13"), ("python", "3.12.0")]));
    }

    #[test]
    fn rejects_two_pinned_versions_of_the_same_package() {
        // NOTE: not a name-encoding collision, but still a duplicate
        // pin that must be rejected.
        let config = parse_pinned(&[("go", "1.1"), ("go", "1.10")]);

        assert_rejects(
            &config,
            ValidationError::DuplicatePackageName {
                name: "go".to_string(),
                occurrences: vec!["pinned@1.1".to_string(), "pinned@1.10".to_string()],
            },
        );
    }

    #[test]
    fn rejects_a_pinned_package_shadowing_a_stable_one() {
        let yaml = r#"
devShell:
  runtime:
    nix: {}
  package:
    stable:
      - name: go
    pinned:
      - name: go
        version: "1.21.13"
"#;
        let config = parse(yaml);

        assert_rejects(
            &config,
            ValidationError::DuplicatePackageName {
                name: "go".to_string(),
                occurrences: vec!["stable".to_string(), "pinned@1.21.13".to_string()],
            },
        );
    }

    #[test]
    fn rejects_the_same_name_declared_stable_and_unstable() {
        let yaml = r#"
devShell:
  runtime:
    nix: {}
  package:
    stable:
      - name: ripgrep
    unstable:
      - name: ripgrep
"#;
        let config = parse(yaml);

        assert_rejects(
            &config,
            ValidationError::DuplicatePackageName {
                name: "ripgrep".to_string(),
                occurrences: vec!["stable".to_string(), "unstable".to_string()],
            },
        );
    }

    #[test]
    fn rejects_task_with_empty_commands() {
        let yaml = r#"devShell: {runtime: {nix: {}}, package: {stable: [{name: bash}]}, task: {empty-task: {commands: []}}}"#;
        let config = parse(yaml);
        let expected = ValidationError::EmptyTaskCommands("empty-task".to_string());
        assert_rejects(&config, expected);
    }

    #[test]
    fn static_validate_config_does_not_emit_docker_only_warnings() {
        let yaml = r#"
devShell:
  runtime:
    docker: {}
  package:
    stable:
      - name: bash
  env:
    dotenv:
      - ~/.secrets.env
  shellAlias:
    - ~/.bash_aliases
"#;
        let config = parse(yaml);

        assert_valid(&config);
    }

    #[test]
    fn diagnoses_unmounted_dotenv_and_shell_alias_paths_including_lexical_escapes() {
        let yaml = r#"
devShell:
  runtime:
    nix: {}
  package:
    stable:
      - name: bash
  env:
    dotenv:
      - .env
      - ./sub/../.env.local
      - ~/.secrets.env
      - /etc/app.env
      - ./..
      - a/../../outside.env
  shellAlias:
    - ./aliases.sh
    - ~/.bash_aliases
    - $HOME/.aliases
    - /etc/aliases.sh
"#;
        let config = parse(yaml);

        assert_eq!(
            diagnose_docker_unmounted_host_paths(&config),
            vec![
                Diagnostic::DockerUnmountedDotenvPath("~/.secrets.env".to_string()),
                Diagnostic::DockerUnmountedDotenvPath("/etc/app.env".to_string()),
                Diagnostic::DockerUnmountedDotenvPath("./..".to_string()),
                Diagnostic::DockerUnmountedDotenvPath("a/../../outside.env".to_string()),
                Diagnostic::DockerUnmountedShellAliasPath("~/.bash_aliases".to_string()),
                Diagnostic::DockerUnmountedShellAliasPath("$HOME/.aliases".to_string()),
                Diagnostic::DockerUnmountedShellAliasPath("/etc/aliases.sh".to_string()),
            ]
        );
    }

    fn docker_yaml(network: &str, ports: &str) -> DevShellDefinition {
        parse(&format!(
            "devShell:\n  runtime:\n    docker:\n      network: {network}\n      ports: {ports}\n  package:\n    stable:\n      - name: bash\n"
        ))
    }

    #[test]
    fn warns_when_ports_are_discarded_by_none_or_host_network() {
        for network in ["none", "host"] {
            let config = docker_yaml(network, r#"["8080:8080", "127.0.0.1:9000:9000"]"#);

            assert_eq!(
                diagnose_docker_discarded_port_mappings(&config),
                vec![Diagnostic::DockerPortsDiscardedByNetworkMode {
                    network: network.to_string(),
                    ports: vec!["8080:8080".to_string(), "127.0.0.1:9000:9000".to_string()],
                }]
            );
        }
    }

    #[test]
    fn does_not_warn_when_ports_can_be_published_or_are_absent() {
        let bridge_with_ports = docker_yaml("bridge", r#"["8080:8080"]"#);
        let none_without_ports = docker_yaml("none", "[]");
        let no_docker_section =
            parse("devShell: {runtime: {nix: {}}, package: {stable: [{name: bash}]}}");

        assert!(diagnose_docker_discarded_port_mappings(&bridge_with_ports).is_empty());
        assert!(diagnose_docker_discarded_port_mappings(&none_without_ports).is_empty());
        assert!(diagnose_docker_discarded_port_mappings(&no_docker_section).is_empty());
    }

    #[test]
    fn diagnoses_unmounted_path_on_explicit_optional_dotenv_entry() {
        let yaml = r#"
devShell:
  runtime:
    nix: {}
  package:
    stable:
      - name: bash
  env:
    dotenv:
      - path: ~/.secrets.env
        optional: true
"#;
        let config = parse(yaml);

        assert_eq!(
            diagnose_docker_unmounted_host_paths(&config),
            vec![Diagnostic::DockerUnmountedDotenvPath(
                "~/.secrets.env".to_string()
            )]
        );
    }

    #[test]
    fn rejects_docker_volume_target_conflicting_with_workdir() {
        let yaml = r#"
devShell:
  runtime:
    docker:
      workdir: /app
      volumes:
        - type: volume
          source: cache
          target: /app
  package:
    stable:
      - name: bash
"#;
        let config = parse(yaml);
        assert_rejects(
            &config,
            ValidationError::DockerVolumeTargetConflictsWithWorkdir("/app".to_string()),
        );
    }

    #[test]
    fn rejects_docker_volume_target_at_or_beneath_hidden_path() {
        for target in ["/workspace/secrets", "/workspace/secrets/cache"] {
            let config = parse(&format!(
                "devShell:\n  runtime:\n    docker:\n      hiddenPaths: [secrets]\n      volumes:\n        - {{type: volume, source: cache, target: {target}}}\n  package:\n    stable:\n      - name: bash\n"
            ));
            assert_rejects(
                &config,
                ValidationError::DockerVolumeTargetInsideHiddenPath {
                    target: target.to_string(),
                    hidden_path: "secrets".to_string(),
                },
            );
        }

        assert_valid(&parse(
            "devShell:\n  runtime:\n    docker:\n      hiddenPaths: [secrets]\n      volumes:\n        - {type: volume, source: cache, target: /workspace/secrets-cache}\n        - {type: volume, source: other, target: /data/secrets}\n  package:\n    stable:\n      - name: bash\n",
        ));
    }

    #[test]
    fn diagnoses_dotenv_and_shell_alias_concealed_by_hidden_paths() {
        let config = parse(
            "devShell:\n  runtime:\n    docker:\n      hiddenPaths: [.env, private]\n  env:\n    dotenv: [./.env, .env.public]\n  shellAlias: [private/aliases.sh, aliases.sh]\n  package:\n    stable:\n      - name: bash\n",
        );

        assert_eq!(
            diagnose_docker_hidden_paths(&config),
            vec![
                Diagnostic::DockerHiddenDotenvPath("./.env".to_string()),
                Diagnostic::DockerHiddenShellAliasPath("private/aliases.sh".to_string()),
            ]
        );
    }

    #[test]
    fn rejects_reserved_docker_pass_env_names() {
        for reserved in [
            "HOME",
            "PATH",
            "SSL_CERT_FILE",
            "NIX_SSL_CERT_FILE",
            "LAZYNIX_TEST_MODE",
        ] {
            let yaml = format!(
                "devShell:\n  runtime:\n    docker:\n      passEnv:\n        - GITHUB_TOKEN\n        - {reserved}\n  package:\n    stable:\n      - name: bash\n"
            );
            let config = parse(&yaml);
            assert_rejects(
                &config,
                ValidationError::ReservedDockerPassEnv(reserved.to_string()),
            );
        }
    }

    #[test]
    fn accepts_non_reserved_docker_pass_env_names() {
        let config = parse(
            "devShell:\n  runtime:\n    docker:\n      passEnv:\n        - GITHUB_TOKEN\n        - HOMEBREW_PREFIX\n  package:\n    stable:\n      - name: bash\n",
        );
        assert_valid(&config);
    }

    #[test]
    fn rejects_duplicate_docker_volume_targets() {
        let yaml = r#"
devShell:
  runtime:
    docker:
      volumes:
        - type: volume
          source: cache-a
          target: /data
        - type: bind
          source: ./local
          target: /data
  package:
    stable:
      - name: bash
"#;
        let config = parse(yaml);
        assert_rejects(
            &config,
            ValidationError::DuplicateDockerVolumeTarget("/data".to_string()),
        );
    }

    #[test]
    fn diagnoses_host_bind_mounts_outside_workspace_and_ignores_workspace_or_named_volumes() {
        let yaml = r#"
devShell:
  runtime:
    docker:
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
          source: /opt/datasets
          target: /data/shared
        - type: bind
          source: ../sibling
          target: /data/sibling
  package:
    stable:
      - name: bash
"#;
        let config = parse(yaml);
        assert_eq!(
            diagnose_docker_host_bind_mounts(&config),
            vec![
                Diagnostic::DockerBindMountOutsideWorkspace {
                    source: "~/.gitconfig".to_string(),
                    target: "/home/lazynix/.gitconfig".to_string(),
                    readonly: true,
                },
                Diagnostic::DockerBindMountOutsideWorkspace {
                    source: "/opt/datasets".to_string(),
                    target: "/data/shared".to_string(),
                    readonly: false,
                },
                Diagnostic::DockerBindMountOutsideWorkspace {
                    source: "../sibling".to_string(),
                    target: "/data/sibling".to_string(),
                    readonly: false,
                },
            ]
        );
    }
}
