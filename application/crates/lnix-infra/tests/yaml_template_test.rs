//! Verifies the bundled `lazynix.yaml.template` documents the pinned-package
//! example so that users can uncomment it into a working configuration. This
//! lives separately from the `FsProjectScaffolder` unit tests because the
//! concern (template *content* correctness) is independent of the scaffolder
//! (which owns *how* the file is written).

use lnix_domain::{
    DevShellDefinition, DevShellRuntimeOverride, DockerContainerConfig, DockerContainerUser,
    DockerTargetArch, Env, PinnedPackageEntry, RuntimeSelectionError, SelectedRuntime,
    render_flake,
};

const YAML_TEMPLATE: &str = include_str!("../templates/lazynix.yaml.template");
const FLAKE_INIT_TEMPLATE: &str = include_str!("../templates/flake.nix.init.template");

fn extract_pinned_example_yaml() -> String {
    let (_, after) = YAML_TEMPLATE
        .split_once("    pinned: []\n")
        .expect("template must contain `pinned: []`");
    after
        .lines()
        .map_while(|line| line.strip_prefix("    # "))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn yaml_template_documents_pinned_usage() {
    assert!(YAML_TEMPLATE.contains("#   - name: go"));
    assert!(YAML_TEMPLATE.contains("#     version: \"1.21.13\""));
    assert!(YAML_TEMPLATE.contains("`name` and `version`"));
    assert!(YAML_TEMPLATE.contains("NOT a single string"));
    assert!(YAML_TEMPLATE.contains("lnix search"));
    assert!(YAML_TEMPLATE.contains("replace `pinned: []`"));

    let example = extract_pinned_example_yaml();
    let entries: Vec<PinnedPackageEntry> =
        serde_yaml::from_str(&example).expect("pinned example must parse");

    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name.as_str(), "go");
    assert_eq!(entries[0].version.as_str(), "1.21.13");
}

#[test]
fn yaml_template_describes_flake_embedding_not_write_back() {
    assert!(
        YAML_TEMPLATE.contains("embedded in the generated flake.nix"),
        "template should explain that the pinned commit is embedded in flake.nix"
    );
    assert!(
        !YAML_TEMPLATE.contains("written back"),
        "template must not promise write-back to lazynix.yaml"
    );
    assert!(
        !YAML_TEMPLATE.contains("resolvedCommit"),
        "template must not surface resolvedCommit as user-facing state"
    );
    assert!(
        !YAML_TEMPLATE.contains("resolvedAttr"),
        "template must not surface resolvedAttr as user-facing state"
    );
}

#[test]
fn yaml_template_does_not_reference_nonexistent_docs_path() {
    assert!(
        !YAML_TEMPLATE.contains("docs/"),
        "template must not reference the removed docs/ directory; \
         point users at README.md's \"Configure Your Environment\" section instead"
    );
}

#[test]
fn yaml_template_documents_task_usage() {
    assert!(
        YAML_TEMPLATE.contains("# test:"),
        "template must keep the existing `test:` example"
    );
    assert!(
        YAML_TEMPLATE.contains("# task:"),
        "template must document a commented-out `task:` example"
    );
    assert!(
        YAML_TEMPLATE.contains("lnix task"),
        "template must explain that task entries are invoked via `lnix task <name>`"
    );
}

/// Removes the comment marks from the `default:` and `docker:` examples under
/// `runtime:`, the way a user enabling them would.
fn template_with_runtime_examples_enabled() -> String {
    let lines: Vec<&str> = YAML_TEMPLATE.lines().collect();
    let position_of = |marker: &str| {
        lines
            .iter()
            .position(|line| *line == marker)
            .unwrap_or_else(|| panic!("template must contain `{marker}`"))
    };

    let default_line = position_of("    # default: docker");
    let docker_header = position_of("    # docker:");
    let docker_body_len = lines[docker_header + 1..]
        .iter()
        .take_while(|line| line.starts_with("    #   "))
        .count();
    let docker_example = docker_header..=docker_header + docker_body_len;

    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let enabled = index == default_line || docker_example.contains(&index);
            match line.strip_prefix("    # ").filter(|_| enabled) {
                Some(rest) => format!("    {rest}"),
                None => line.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn yaml_template_declares_only_nix_runtime() {
    let config: DevShellDefinition =
        serde_yaml::from_str(YAML_TEMPLATE).expect("lazynix.yaml.template must parse");
    let dev_shell = &config.dev_shell;

    assert!(dev_shell.docker_config().is_none());
    assert_eq!(dev_shell.select_runtime(None), Ok(SelectedRuntime::Nix));
    assert_eq!(
        dev_shell.select_runtime(Some(DevShellRuntimeOverride::Nix)),
        Ok(SelectedRuntime::Nix)
    );
    assert_eq!(
        dev_shell.select_runtime(Some(DevShellRuntimeOverride::Docker)),
        Err(RuntimeSelectionError::DockerNotDeclared)
    );
}

#[test]
fn yaml_template_docker_and_default_examples_declare_both_runtimes() {
    let enabled = template_with_runtime_examples_enabled();
    let config: DevShellDefinition =
        serde_yaml::from_str(&enabled).expect("template with examples enabled must parse");
    let dev_shell = &config.dev_shell;

    let parsed: &DockerContainerConfig = dev_shell
        .docker_config()
        .expect("enabling the docker example declares docker");
    assert_eq!(parsed.arch, Some(DockerTargetArch::X86_64));
    assert_eq!(parsed.workdir.as_str(), "/workspace");
    assert_eq!(parsed.network.as_str(), "bridge");
    assert!(!parsed.readonly);
    assert_eq!(parsed.user, DockerContainerUser::Host);
    assert_eq!(parsed.ports.len(), 1);
    assert_eq!(parsed.pass_env.len(), 1);
    assert_eq!(parsed.volumes.len(), 2);
    assert_eq!(parsed.hidden_paths.len(), 1);

    assert!(matches!(
        dev_shell.select_runtime(None),
        Ok(SelectedRuntime::Docker(_))
    ));
    assert_eq!(
        dev_shell.select_runtime(Some(DevShellRuntimeOverride::Nix)),
        Ok(SelectedRuntime::Nix)
    );
}

#[test]
fn yaml_template_documents_required_and_optional_dotenv_entries() {
    let (_, after_header) = YAML_TEMPLATE
        .split_once("  # env:\n")
        .expect("template must contain commented `env:` block");
    let env_yaml = after_header
        .lines()
        .map_while(|line| line.strip_prefix("  #   "))
        .collect::<Vec<_>>()
        .join("\n");

    let env: Env = serde_yaml::from_str(&env_yaml).expect("commented env example must parse");

    assert_eq!(env.dotenv.len(), 2);
    assert_eq!(env.dotenv[0].path(), ".env");
    assert!(!env.dotenv[0].is_optional());
    assert_eq!(env.dotenv[1].path(), ".env.local");
    assert!(env.dotenv[1].is_optional());
}

#[test]
fn yaml_template_leaves_shell_hook_empty() {
    let config: DevShellDefinition =
        serde_yaml::from_str(YAML_TEMPLATE).expect("lazynix.yaml.template must parse");

    assert!(config.dev_shell.shell_hook.is_empty());
}

#[test]
fn yaml_template_documents_shell_hook_printing_to_stderr() {
    let (_, after_header) = YAML_TEMPLATE
        .split_once("  # shellHook:\n")
        .expect("template must contain commented `shellHook:` block");
    let shell_hook_yaml = after_header
        .lines()
        .map_while(|line| line.strip_prefix("  #   "))
        .collect::<Vec<_>>()
        .join("\n");

    let shell_hook: Vec<String> =
        serde_yaml::from_str(&shell_hook_yaml).expect("commented shellHook example must parse");

    assert_eq!(shell_hook.len(), 1);
    assert!(shell_hook[0].ends_with(">&2"));
}

#[test]
fn flake_init_template_matches_rendered_yaml_template() {
    let config: DevShellDefinition =
        serde_yaml::from_str(YAML_TEMPLATE).expect("lazynix.yaml.template must parse");
    let rendered = render_flake(&config, None, None);

    assert_eq!(FLAKE_INIT_TEMPLATE, rendered);
}
