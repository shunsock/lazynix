//! Renders the Nix-native `packages.docker` OCI image section and its
//! supporting `let` bindings.
//!
//! All generated Nix bindings carry the `lazynixDocker*` prefix so they
//! remain globally unambiguous inside `flake.nix` and never collide with
//! `FlakeReader`'s `pinnedPkgs-*` cache-recovery prefix.

use crate::service::docker_runtime::{
    DOCKER_DEVSHELL_DEFAULT_TAG, DOCKER_DEVSHELL_IMAGE_NAME, DOCKER_NON_ROOT_HOME_DIR,
};
use crate::{
    DevShellDefinition, DockerVolumeMount, PackageEntry, PackageName, PackageVersion,
    PinnedPackageEntry,
};

use super::pinned::{binding_name, input_name, replace_dots_with_hyphens};
use super::shell_hook::SHARED_SHELL_HOOK_SCRIPT_BINDING;

/// Prefix of the `let` binding for a Docker-targeted pinned package
/// (`lazynixDockerPinnedPkgs-<name>-<dashed-version>`).
///
/// CONSTRAINT: Must NOT start with [`super::pinned::PINNED_BINDING_PREFIX`]
/// (`"pinnedPkgs-"`), otherwise `FsFlakeReader` would match Docker lines
/// when recovering cached pinned resolutions from `flake.nix`.
pub const DOCKER_PINNED_BINDING_PREFIX: &str = "lazynixDockerPinnedPkgs-";

const HOST_STABLE_PACKAGES_BINDING: &str = "stablePackages";
const DOCKER_TARGET_SYSTEM_BINDING: &str = "lazynixDockerTargetSystem";
const DOCKER_STABLE_PACKAGES_BINDING: &str = "lazynixDockerStablePackages";
const DOCKER_UNSTABLE_PACKAGES_BINDING: &str = "lazynixDockerUnstablePackages";
const DOCKER_INIT_SCRIPT_BINDING: &str = "lazynixDockerInitScript";
const DOCKER_ENTRYPOINT_BINDING: &str = "lazynixDockerEntrypoint";
const DOCKER_BIN_SH_BINDING: &str = "lazynixDockerBinSh";
const DOCKER_USR_BIN_ENV_BINDING: &str = "lazynixDockerUsrBinEnv";

/// Encodes `(name, version)` into the Docker `let`-binding name
/// `lazynixDockerPinnedPkgs-<name>-<dashed-version>`.
pub fn docker_pinned_binding_name(name: &PackageName, version: &PackageVersion) -> String {
    let dashed_version = replace_dots_with_hyphens(version.as_str());
    format!("{DOCKER_PINNED_BINDING_PREFIX}{name}-{dashed_version}")
}

fn render_docker_target_system_expr(config: &DevShellDefinition) -> String {
    let docker_config = config.dev_shell.effective_docker_config();
    match docker_config.explicit_nix_target_system() {
        Some(explicit_system) => format!("\"{explicit_system}\""),
        None => "builtins.replaceStrings [ \"darwin\" ] [ \"linux\" ] system".to_string(),
    }
}

fn render_docker_architecture_expr(config: &DevShellDefinition) -> String {
    let docker_config = config.dev_shell.effective_docker_config();
    match docker_config.explicit_docker_arch() {
        Some(explicit_arch) => format!("\"{explicit_arch}\""),
        None => format!("{DOCKER_STABLE_PACKAGES_BINDING}.go.GOARCH"),
    }
}

fn render_conditional_nixpkgs_import(
    docker_binding: &str,
    native_binding: &str,
    flake_input: &str,
    allow_unfree: bool,
) -> String {
    format!(
        "        {docker_binding} =\n          if {DOCKER_TARGET_SYSTEM_BINDING} == system then {native_binding}\n          else import {flake_input} {{\n            system = {DOCKER_TARGET_SYSTEM_BINDING};\n            config.allowUnfree = {allow_unfree};\n          }};"
    )
}

/// Renders the `let` bindings for the Docker target package sets and
/// entrypoint derivations.
///
/// Positional arguments `"$@"` are saved and cleared around `source` in
/// `lazynix-docker-entrypoint` so sourced `.env` files and `shellHook`
/// commands observe `$# == 0` (matching `nix develop -c`) and cannot
/// corrupt `"$@"` via `set --` or `shift`.
pub(super) fn render_docker_let_bindings(
    config: &DevShellDefinition,
    resolved_pinned: &[&PinnedPackageEntry],
) -> String {
    let allow_unfree = config.dev_shell.allow_unfree;
    let target_system_expr = render_docker_target_system_expr(config);

    let mut sections = vec![
        format!("        {DOCKER_TARGET_SYSTEM_BINDING} = {target_system_expr};"),
        render_conditional_nixpkgs_import(
            DOCKER_STABLE_PACKAGES_BINDING,
            "stablePackages",
            "nixpkgs",
            allow_unfree,
        ),
        render_conditional_nixpkgs_import(
            DOCKER_UNSTABLE_PACKAGES_BINDING,
            "unstablePackages",
            "nixpkgs-unstable",
            allow_unfree,
        ),
    ];

    for entry in resolved_pinned {
        let docker_pinned = docker_pinned_binding_name(&entry.name, &entry.version);
        let native_pinned = binding_name(&entry.name, &entry.version);
        let flake_input = input_name(&entry.name, &entry.version);
        sections.push(render_conditional_nixpkgs_import(
            &docker_pinned,
            &native_pinned,
            &flake_input,
            allow_unfree,
        ));
    }

    sections.push(format!(
        "        {DOCKER_INIT_SCRIPT_BINDING} = {HOST_STABLE_PACKAGES_BINDING}.writeText \"lazynix-docker-init.sh\" {SHARED_SHELL_HOOK_SCRIPT_BINDING};"
    ));
    sections.push(format!(
        r#"        {DOCKER_ENTRYPOINT_BINDING} = {HOST_STABLE_PACKAGES_BINDING}.writeTextFile {{
          name = "lazynix-docker-entrypoint";
          destination = "/bin/lazynix-docker-entrypoint";
          executable = true;
          checkPhase = ''
            ${{{HOST_STABLE_PACKAGES_BINDING}.bash}}/bin/bash -n "$target"
          '';
          text = ''
            #!${{{DOCKER_STABLE_PACKAGES_BINDING}.bashInteractive}}/bin/bash
            lazynix_docker_uid=$(${{{DOCKER_STABLE_PACKAGES_BINDING}.coreutils}}/bin/id -u)
            lazynix_docker_gid=$(${{{DOCKER_STABLE_PACKAGES_BINDING}.coreutils}}/bin/id -g)
            if [ -w /etc/passwd ] && ! ${{{DOCKER_STABLE_PACKAGES_BINDING}.gnugrep}}/bin/grep -q "^[^:]*:[^:]*:''${{lazynix_docker_uid}}:" /etc/passwd 2>/dev/null; then
              printf 'lazynix:x:%s:%s:LazyNix User:%s:/bin/bash\n' "$lazynix_docker_uid" "$lazynix_docker_gid" "''${{HOME:-{DOCKER_NON_ROOT_HOME_DIR}}}" >> /etc/passwd 2>/dev/null || true
            fi
            if [ -w /etc/group ] && ! ${{{DOCKER_STABLE_PACKAGES_BINDING}.gnugrep}}/bin/grep -q "^[^:]*:[^:]*:''${{lazynix_docker_gid}}:" /etc/group 2>/dev/null; then
              printf 'lazynix:x:%s:\n' "$lazynix_docker_gid" >> /etc/group 2>/dev/null || true
            fi
            unset lazynix_docker_uid lazynix_docker_gid
            if [ "$#" -eq 0 ]; then
              exec ${{{DOCKER_STABLE_PACKAGES_BINDING}.bashInteractive}}/bin/bash --rcfile ${{{DOCKER_INIT_SCRIPT_BINDING}}} -i
            else
              lazynix_docker_saved_args=("$@")
              set --
              source ${{{DOCKER_INIT_SCRIPT_BINDING}}}
              set -- "''${{lazynix_docker_saved_args[@]}}"
              unset lazynix_docker_saved_args
              exec "$@"
            fi
          '';
        }};"#
    ));
    sections.push(format!(
        r#"        {DOCKER_BIN_SH_BINDING} = {HOST_STABLE_PACKAGES_BINDING}.runCommand "lazynix-docker-bin-sh" {{ }} ''
          mkdir -p $out/bin
          ln -s ${{{DOCKER_STABLE_PACKAGES_BINDING}.bashInteractive}}/bin/bash $out/bin/sh
        '';"#
    ));
    sections.push(format!(
        r#"        {DOCKER_USR_BIN_ENV_BINDING} = {HOST_STABLE_PACKAGES_BINDING}.runCommand "lazynix-docker-usr-bin-env" {{ }} ''
          mkdir -p $out/usr/bin
          ln -s ${{{DOCKER_STABLE_PACKAGES_BINDING}.coreutils}}/bin/env $out/usr/bin/env
        '';"#
    ));

    sections.join("\n")
}

fn render_docker_channel_contents(import_binding: &str, entries: &[PackageEntry]) -> String {
    entries
        .iter()
        .map(|entry| format!("            {import_binding}.{}", entry.name))
        .collect::<Vec<_>>()
        .join("\n")
}

fn render_docker_pinned_contents(resolved_pinned: &[&PinnedPackageEntry]) -> String {
    resolved_pinned
        .iter()
        .map(|entry| {
            let binding = docker_pinned_binding_name(&entry.name, &entry.version);
            let attr = entry
                .resolved_attr
                .as_ref()
                .expect("filtered by collect_resolved");
            format!("            {binding}.{attr}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn labeled_docker_group(label: &str, body: &str) -> Option<String> {
    if body.is_empty() {
        return None;
    }
    Some(format!("            # {label} packages\n{body}"))
}

/// Renders `contents` for `dockerTools.buildLayeredImage`.
///
/// User-declared packages are emitted *before* fallback base runtime
/// packages because `buildLayeredImage` merges paths via `symlinkJoin`
/// (first entry wins on `/bin/*` collisions), ensuring user-pinned or
/// unstable overrides of `bash`, `coreutils`, or `gnugrep` take effect.
fn render_docker_contents(
    config: &DevShellDefinition,
    resolved_pinned: &[&PinnedPackageEntry],
) -> String {
    let base_runtime_packages = format!(
        r#"            # Base runtime packages for isolated Docker DevShell
            {DOCKER_STABLE_PACKAGES_BINDING}.bashInteractive
            {DOCKER_STABLE_PACKAGES_BINDING}.coreutils
            {DOCKER_STABLE_PACKAGES_BINDING}.gnugrep
            {DOCKER_BIN_SH_BINDING}
            {DOCKER_USR_BIN_ENV_BINDING}
            {HOST_STABLE_PACKAGES_BINDING}.dockerTools.caCertificates
            {HOST_STABLE_PACKAGES_BINDING}.dockerTools.fakeNss
            {DOCKER_ENTRYPOINT_BINDING}"#
    );

    let package = &config.dev_shell.package;
    let user_groups = [
        labeled_docker_group("Pinned", &render_docker_pinned_contents(resolved_pinned)),
        labeled_docker_group(
            "Unstable",
            &render_docker_channel_contents(DOCKER_UNSTABLE_PACKAGES_BINDING, &package.unstable),
        ),
        labeled_docker_group(
            "Stable",
            &render_docker_channel_contents(DOCKER_STABLE_PACKAGES_BINDING, &package.stable),
        ),
    ];

    let mut all_sections: Vec<String> = user_groups.into_iter().flatten().collect();
    all_sections.push(base_runtime_packages);
    all_sections.join("\n")
}

/// Returns image-relative directories (parents first, deduplicated) that
/// must exist in the image as world-writable mount points for
/// `docker.volumes`.
///
/// Docker creates missing mount points (and their missing parents) as
/// `root:root 0755`, and seeds a fresh named volume with the ownership
/// and mode of the image directory it is mounted over. Pre-creating them
/// with `1777` therefore keeps both the volume and sibling paths such as
/// `~/.cache/<other-tool>` writable for non-root `docker.user` values.
/// A `type: bind` target itself is excluded because it may be a file
/// (e.g. `~/.gitconfig`); only its parents are pre-created.
fn writable_mount_point_directories(volumes: &[DockerVolumeMount]) -> Vec<String> {
    let mut directories: Vec<String> = Vec::new();
    for mount in volumes {
        let segments: Vec<&str> = mount
            .target()
            .as_str()
            .trim_start_matches('/')
            .split('/')
            .collect();
        let depth = match mount {
            DockerVolumeMount::Volume { .. } => segments.len(),
            DockerVolumeMount::Bind { .. } => segments.len() - 1,
        };
        for end in 1..=depth {
            let directory = segments[..end].join("/");
            if !directories.contains(&directory) {
                directories.push(directory);
            }
        }
    }
    directories
}

/// Renders `extraCommands` lines creating [`writable_mount_point_directories`]
/// with mode `1777`, leaving directories that already exist in the image
/// (e.g. `etc`, `root`, `home/lazynix`) untouched.
fn render_writable_mount_point_commands(volumes: &[DockerVolumeMount]) -> String {
    writable_mount_point_directories(volumes)
        .into_iter()
        .map(|directory| {
            format!("\n            [ -d ./{directory} ] || mkdir -m 1777 -- ./{directory}")
        })
        .collect()
}

/// Renders the `packages.docker` attribute inside `eachDefaultSystem`.
///
/// Image assembly (`dockerTools.buildLayeredImage`), static helper files
/// (`caCertificates`, `fakeNss`, entrypoint scripts, and `/bin/sh` /
/// `/usr/bin/env` symlinks) are built with host `stablePackages`, while
/// container runtime binaries come from the target Linux package sets.
/// This allows macOS and cross-architecture hosts to build Linux OCI
/// images without a Linux builder whenever target packages are cached.
pub(super) fn render_docker_package_output(
    config: &DevShellDefinition,
    resolved_pinned: &[&PinnedPackageEntry],
) -> String {
    let docker_config = config.dev_shell.effective_docker_config();
    let architecture_expr = render_docker_architecture_expr(config);
    let contents = render_docker_contents(config, resolved_pinned);
    let workdir = docker_config.workdir.as_str();

    let non_root_home_rel = DOCKER_NON_ROOT_HOME_DIR.trim_start_matches('/');
    let mount_point_commands = render_writable_mount_point_commands(&docker_config.volumes);

    // NOTE: the bind-mounted workspace can appear owned by another UID,
    // which makes git refuse it unless marked as a safe.directory.
    format!(
        r#"        packages.docker = {HOST_STABLE_PACKAGES_BINDING}.dockerTools.buildLayeredImage {{
          name = "{DOCKER_DEVSHELL_IMAGE_NAME}";
          tag = "{DOCKER_DEVSHELL_DEFAULT_TAG}";
          architecture = {architecture_expr};
          contents = [
{contents}
          ];
          extraCommands = ''
            mkdir -p -m 1777 tmp
            mkdir -p -m 0700 root
            mkdir -p -m 1777 {non_root_home_rel}
            mkdir -p -m 0755 etc
            rm -f etc/passwd etc/group
            cat ${{{HOST_STABLE_PACKAGES_BINDING}.dockerTools.fakeNss}}/etc/passwd > etc/passwd
            cat ${{{HOST_STABLE_PACKAGES_BINDING}.dockerTools.fakeNss}}/etc/group > etc/group
            chmod 0666 etc/passwd etc/group
            printf '[safe]\n\tdirectory = %s\n\tdirectory = %s\n' '{workdir}' '{workdir}/*' > etc/gitconfig{mount_point_commands}
          '';
          config = {{
            Entrypoint = [ "${{{DOCKER_ENTRYPOINT_BINDING}}}/bin/lazynix-docker-entrypoint" ];
            WorkingDir = "{workdir}";
            Env = [
              "HOME=/root"
              "LANG=C.UTF-8"
              "NIX_SSL_CERT_FILE=${{{HOST_STABLE_PACKAGES_BINDING}.cacert}}/etc/ssl/certs/ca-bundle.crt"
              "PATH=/bin:/sbin:/usr/bin:/usr/sbin"
              "SSL_CERT_FILE=${{{HOST_STABLE_PACKAGES_BINDING}.cacert}}/etc/ssl/certs/ca-bundle.crt"
              "TERM=xterm-256color"
            ];
          }};
        }};"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docker_pinned_prefix_never_collides_with_native_flake_reader_prefix() {
        assert!(
            !DOCKER_PINNED_BINDING_PREFIX.starts_with(super::super::pinned::PINNED_BINDING_PREFIX)
        );
    }

    #[test]
    fn tracks_host_arch_on_linux_by_default_and_protects_positional_args() {
        let config: DevShellDefinition = serde_yaml::from_str(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        )
        .unwrap();

        let bindings = render_docker_let_bindings(&config, &[]);
        let output = render_docker_package_output(&config, &[]);

        assert!(bindings.contains(
            "lazynixDockerTargetSystem = builtins.replaceStrings [ \"darwin\" ] [ \"linux\" ] system;"
        ));
        assert!(bindings.contains(
            "lazynixDockerInitScript = stablePackages.writeText \"lazynix-docker-init.sh\" lazynixShellHookScript;"
        ));
        assert!(bindings.contains("lazynixDockerEntrypoint = stablePackages.writeTextFile {"));
        assert!(bindings.contains("#!${lazynixDockerStablePackages.bashInteractive}/bin/bash"));
        assert!(
            bindings.contains(
                "lazynix_docker_uid=$(${lazynixDockerStablePackages.coreutils}/bin/id -u)"
            )
        );
        assert!(bindings.contains("''${HOME:-/home/lazynix}"));
        assert!(bindings.contains("lazynix_docker_saved_args=(\"$@\")"));
        assert!(bindings.contains("set --\n              source ${lazynixDockerInitScript}"));
        assert!(bindings.contains("unset lazynix_docker_saved_args"));
        assert!(bindings.contains("lazynixDockerBinSh = stablePackages.runCommand"));
        assert!(bindings.contains("lazynixDockerUsrBinEnv = stablePackages.runCommand"));
        assert!(
            output.contains("packages.docker = stablePackages.dockerTools.buildLayeredImage {")
        );
        assert!(output.contains("mkdir -p -m 1777 home/lazynix"));
        assert!(output.contains("chmod 0666 etc/passwd etc/group"));
        assert!(output.contains("'/workspace' '/workspace/*' > etc/gitconfig"));
        assert!(output.contains("architecture = lazynixDockerStablePackages.go.GOARCH;"));
        assert!(output.contains("stablePackages.dockerTools.caCertificates"));
        assert!(output.contains("stablePackages.dockerTools.fakeNss"));
        assert!(
            output.contains("SSL_CERT_FILE=${stablePackages.cacert}/etc/ssl/certs/ca-bundle.crt")
        );
    }

    #[test]
    fn pre_creates_world_writable_mount_points_for_volumes_and_bind_parents() {
        let config: DevShellDefinition = serde_yaml::from_str(
            r#"
devShell:
  runtime:
    docker:
      volumes:
        - type: volume
          source: uv-cache
          target: /home/lazynix/.cache/uv
        - type: volume
          source: pip-cache
          target: /home/lazynix/.cache/pip
        - type: bind
          source: ~/.gitconfig
          target: /home/lazynix/.gitconfig
        - type: bind
          source: ./data
          target: /data
  package:
    stable:
      - name: bash
"#,
        )
        .unwrap();

        assert_eq!(
            writable_mount_point_directories(&config.dev_shell.effective_docker_config().volumes),
            vec![
                "home",
                "home/lazynix",
                "home/lazynix/.cache",
                "home/lazynix/.cache/uv",
                "home/lazynix/.cache/pip",
            ]
        );

        let output = render_docker_package_output(&config, &[]);
        assert!(
            output
                .contains("> etc/gitconfig\n            [ -d ./home ] || mkdir -m 1777 -- ./home")
        );
        assert!(output.contains(
            "[ -d ./home/lazynix/.cache/uv ] || mkdir -m 1777 -- ./home/lazynix/.cache/uv"
        ));
        assert!(!output.contains("./home/lazynix/.gitconfig"));
        assert!(!output.contains("-- ./data"));
    }

    #[test]
    fn renders_no_mount_point_commands_without_volumes() {
        let config: DevShellDefinition = serde_yaml::from_str(
            "devShell:\n  runtime:\n    nix: {}\n  package:\n    stable:\n      - name: bash\n",
        )
        .unwrap();

        let output = render_docker_package_output(&config, &[]);

        assert!(output.contains("> etc/gitconfig\n          '';"));
        assert!(!output.contains("mkdir -m 1777 --"));
    }

    #[test]
    fn orders_user_packages_before_fallback_base_runtime_packages() {
        let config: DevShellDefinition = serde_yaml::from_str(
            r#"
devShell:
  runtime:
    docker:
      os: linux
      arch: amd64
      workdir: /app
  package:
    stable:
      - name: python312
    unstable:
      - name: coreutils
"#,
        )
        .unwrap();

        let bindings = render_docker_let_bindings(&config, &[]);
        let output = render_docker_package_output(&config, &[]);

        assert!(bindings.contains("lazynixDockerTargetSystem = \"x86_64-linux\";"));
        assert!(output.contains("architecture = \"amd64\";"));
        assert!(output.contains("WorkingDir = \"/app\";"));
        assert!(output.contains("PATH=/bin:/sbin:/usr/bin:/usr/sbin"));
        assert!(output.contains("LANG=C.UTF-8"));

        let unstable_pos = output
            .find("lazynixDockerUnstablePackages.coreutils")
            .unwrap();
        let stable_pos = output
            .find("lazynixDockerStablePackages.python312")
            .unwrap();
        let base_pos = output
            .find("# Base runtime packages for isolated Docker DevShell")
            .unwrap();
        assert!(unstable_pos < stable_pos);
        assert!(stable_pos < base_pos);
    }

    #[test]
    fn renders_base_runtime_packages_only_when_package_section_is_omitted() {
        let config: DevShellDefinition = serde_yaml::from_str(
            "devShell:\n  runtime:\n    nix: {}\n  shellHook:\n    - echo hi\n",
        )
        .unwrap();

        let output = render_docker_package_output(&config, &[]);

        assert!(output.contains("# Base runtime packages for isolated Docker DevShell"));
        assert!(!output.contains("# Stable packages"));
        assert!(!output.contains("# Unstable packages"));
        assert!(!output.contains("# Pinned packages"));
    }
}
