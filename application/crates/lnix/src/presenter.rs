//! Terminal presentation adapter for [`UseCaseEvent`]s.
//!
//! The composition root wires this adapter as the concrete
//! [`ReporterPort`] implementation. Rendering logic lives in the pure
//! functions [`render_event`] and [`target_stream`] so they can be
//! exercised without stdout/stderr capture; [`TerminalPresenter::report`]
//! is a thin write-through that sends each event's lines to the stream
//! [`target_stream`] names.
//!
//! CONSTRAINT: only the output that answers the command (e.g. `search`
//! results, the `task` list, a `lint` report, a `generate --check`
//! verdict) may go to stdout.
//! REASON: `lnix run -- <cmd> | <pipe>` must see only `<cmd>`'s own
//! stdout; progress/status narration mixed in would break the pipe.
//!
//! Placement note: this adapter lives in the `lnix` bin crate rather
//! than `lnix-infra` because `ReporterPort` is defined in `lnix-app`
//! and `lnix-infra` does not depend on `lnix-app`. Other adapters
//! (persistence, gateway) target domain ports and live in `lnix-infra`.

use lnix_app::{ReporterPort, UseCaseEvent};
use lnix_domain::{TaskSummary, format_validation_result, format_validation_result_verbose};

pub struct TerminalPresenter;

impl ReporterPort for TerminalPresenter {
    fn report(&self, event: &UseCaseEvent) {
        if let Some(warning) = render_warning(event) {
            eprintln!("Warning: {warning}");
            return;
        }
        let lines = render_event(event);
        match target_stream(event) {
            OutputStream::Stdout => {
                for line in lines {
                    println!("{line}");
                }
            }
            OutputStream::Stderr => {
                for line in lines {
                    eprintln!("{line}");
                }
            }
        }
    }
}

/// The stream an event's rendered lines are written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputStream {
    Stdout,
    Stderr,
}

/// Classifies `event` as either the command's answer (`Stdout`) or
/// progress/status narration (`Stderr`). See the module-level
/// CONSTRAINT: only the former may reach stdout.
fn target_stream(event: &UseCaseEvent) -> OutputStream {
    match event {
        UseCaseEvent::TaskList(_)
        | UseCaseEvent::NoPackagesToValidate
        | UseCaseEvent::ValidationReport { .. }
        | UseCaseEvent::ProjectInitialized { .. }
        | UseCaseEvent::SearchResults(_)
        | UseCaseEvent::FlakeCheckUpToDate
        | UseCaseEvent::FlakeCheckOutOfDate { .. }
        | UseCaseEvent::FlakeCheckMissing => OutputStream::Stdout,
        UseCaseEvent::ReadingConfig
        | UseCaseEvent::ValidatingConfig
        | UseCaseEvent::ConfigDiagnostic(_)
        | UseCaseEvent::ResolvingPinned { .. }
        | UseCaseEvent::GeneratingFlake
        | UseCaseEvent::FlakeGenerated
        | UseCaseEvent::GitIntentToAddApplied { .. }
        | UseCaseEvent::UpdatingLock
        | UseCaseEvent::LockUpdated
        | UseCaseEvent::LockUpdateSkipped
        | UseCaseEvent::PreparingDockerImage
        | UseCaseEvent::DockerImagePrepared { .. }
        | UseCaseEvent::EnteringDevelopShell
        | UseCaseEvent::EnteringDockerDevelopShell
        | UseCaseEvent::RunningCommand { .. }
        | UseCaseEvent::UsingExistingFlake
        | UseCaseEvent::RunningTask { .. }
        | UseCaseEvent::EnteringTestRun => OutputStream::Stderr,
    }
}

/// Renders the events that belong on stderr, or `None` when the event
/// is ordinary progress output.
fn render_warning(event: &UseCaseEvent) -> Option<String> {
    match event {
        UseCaseEvent::ConfigDiagnostic(message) => Some(message.clone()),
        _ => None,
    }
}

fn render_event(event: &UseCaseEvent) -> Vec<String> {
    match event {
        UseCaseEvent::ReadingConfig => vec!["Reading configuration...".to_string()],
        UseCaseEvent::ValidatingConfig => vec!["Validating configuration...".to_string()],
        // SEE: 下 arm は render_warning が拾うため、ここは exhaustive 用
        UseCaseEvent::ConfigDiagnostic(_) => Vec::new(),
        UseCaseEvent::ResolvingPinned { name, version } => {
            vec![format!("Resolving version for {name} @ {version}...")]
        }
        UseCaseEvent::GeneratingFlake => vec!["Generating flake.nix...".to_string()],
        UseCaseEvent::FlakeGenerated => vec!["✓ flake.nix generated successfully".to_string()],
        UseCaseEvent::GitIntentToAddApplied { paths } => vec![format!(
            "✓ Registered {} with git (git add --intent-to-add) so Nix can read it",
            paths.join(", ")
        )],
        UseCaseEvent::UpdatingLock => vec!["Updating flake.lock...".to_string()],
        UseCaseEvent::LockUpdated => vec!["flake.lock updated successfully".to_string()],
        UseCaseEvent::LockUpdateSkipped => {
            vec!["Skipping flake.lock update (use --update to update)".to_string()]
        }
        UseCaseEvent::PreparingDockerImage => {
            vec!["Building and preparing Docker DevShell image (.#docker)...".to_string()]
        }
        UseCaseEvent::DockerImagePrepared { image_reference } => {
            vec![format!("✓ Docker DevShell image ready ({image_reference})")]
        }
        UseCaseEvent::EnteringDevelopShell => {
            vec![String::new(), "Entering nix develop shell...".to_string()]
        }
        UseCaseEvent::EnteringDockerDevelopShell => vec![
            String::new(),
            "Entering isolated Docker DevShell container...".to_string(),
        ],
        UseCaseEvent::RunningCommand { argv } => vec![
            String::new(),
            format!("Running command: {}", argv.join(" ")),
        ],
        UseCaseEvent::UsingExistingFlake => {
            vec!["Using existing flake.nix (--no-regen specified)".to_string()]
        }
        UseCaseEvent::RunningTask { name, description } => {
            let mut lines = vec![format!("Running task: {name}")];
            if let Some(desc) = description
                && !desc.is_empty()
            {
                lines.push(format!("Description: {desc}"));
            }
            lines.push(String::new());
            lines
        }
        UseCaseEvent::TaskList(tasks) => render_task_list(tasks),
        UseCaseEvent::NoPackagesToValidate => vec!["No packages to validate.".to_string()],
        UseCaseEvent::ValidationReport { result, verbose } => {
            let text = if *verbose {
                format_validation_result_verbose(result)
            } else {
                format_validation_result(result)
            };
            vec![text.trim_end().to_string()]
        }
        UseCaseEvent::ProjectInitialized {
            config_path,
            flake_path,
        } => vec![
            "✓ Initialized LazyNix project".to_string(),
            format!("  - Created: {config_path}"),
            format!("  - Created: {flake_path}"),
            String::new(),
            "Next steps:".to_string(),
            format!("  1. Run 'git add flake.nix {config_path}' to stage the files"),
            format!("  2. Edit {config_path} to configure your environment"),
            "  3. Run 'lnix develop' to generate flake.nix and enter the shell".to_string(),
        ],
        UseCaseEvent::SearchResults(output) => vec![output.trim_end().to_string()],
        UseCaseEvent::EnteringTestRun => {
            vec![String::new(), "Running tests...".to_string()]
        }
        UseCaseEvent::FlakeCheckUpToDate => {
            vec!["✓ flake.nix is up to date with lazynix.yaml".to_string()]
        }
        UseCaseEvent::FlakeCheckOutOfDate { diff } => {
            let mut lines = vec![
                "✗ flake.nix is out of date with lazynix.yaml".to_string(),
                "  run `lnix generate` to regenerate it".to_string(),
            ];
            if !diff.is_empty() {
                lines.push(String::new());
                lines.extend(diff.lines().map(str::to_string));
            }
            lines
        }
        UseCaseEvent::FlakeCheckMissing => vec![
            "✗ flake.nix does not exist".to_string(),
            "  run `lnix generate` to create it".to_string(),
        ],
    }
}

/// Renders the tasks declared in `lazynix.yaml`, sorted by name, with
/// their descriptions aligned in a column.
fn render_task_list(tasks: &[TaskSummary]) -> Vec<String> {
    if tasks.is_empty() {
        return vec!["No tasks defined in lazynix.yaml.".to_string()];
    }

    let name_width = tasks
        .iter()
        .map(|t| t.name.as_str().len())
        .max()
        .unwrap_or(0);
    let mut lines = vec!["Available tasks:".to_string()];
    for t in tasks {
        match t.description.as_deref() {
            Some(desc) if !desc.is_empty() => {
                lines.push(format!("  {:name_width$}  {desc}", t.name.as_str()));
            }
            _ => lines.push(format!("  {}", t.name)),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use lnix_domain::{PackageValidationError, ValidationResult};

    #[test]
    fn renders_reading_config_as_single_line() {
        assert_eq!(
            render_event(&UseCaseEvent::ReadingConfig),
            vec!["Reading configuration...".to_string()]
        );
    }

    #[test]
    fn renders_validating_config_as_single_line() {
        assert_eq!(
            render_event(&UseCaseEvent::ValidatingConfig),
            vec!["Validating configuration...".to_string()]
        );
    }

    #[test]
    fn renders_config_diagnostic_as_empty_because_it_targets_stderr() {
        assert_eq!(
            render_event(&UseCaseEvent::ConfigDiagnostic("boom".to_string())),
            Vec::<String>::new()
        );
    }

    #[test]
    fn renders_config_diagnostic_message_as_warning() {
        assert_eq!(
            render_warning(&UseCaseEvent::ConfigDiagnostic("boom".to_string())),
            Some("boom".to_string())
        );
    }

    #[test]
    fn renders_progress_events_without_a_warning() {
        assert_eq!(render_warning(&UseCaseEvent::ReadingConfig), None);
    }

    #[test]
    fn renders_resolving_pinned_with_name_and_version() {
        let event = UseCaseEvent::ResolvingPinned {
            name: "hello".parse().unwrap(),
            version: "2.12".parse().unwrap(),
        };
        assert_eq!(
            render_event(&event),
            vec!["Resolving version for hello @ 2.12...".to_string()]
        );
    }

    #[test]
    fn renders_generating_flake_line() {
        assert_eq!(
            render_event(&UseCaseEvent::GeneratingFlake),
            vec!["Generating flake.nix...".to_string()]
        );
    }

    #[test]
    fn renders_flake_generated_success_line() {
        assert_eq!(
            render_event(&UseCaseEvent::FlakeGenerated),
            vec!["✓ flake.nix generated successfully".to_string()]
        );
    }

    #[test]
    fn renders_git_intent_to_add_applied_with_joined_paths() {
        let event = UseCaseEvent::GitIntentToAddApplied {
            paths: vec!["flake.nix".to_string(), "flake.lock".to_string()],
        };
        assert_eq!(
            render_event(&event),
            vec![
                "✓ Registered flake.nix, flake.lock with git (git add --intent-to-add) so Nix can read it"
                    .to_string()
            ]
        );
    }

    #[test]
    fn renders_updating_lock_line() {
        assert_eq!(
            render_event(&UseCaseEvent::UpdatingLock),
            vec!["Updating flake.lock...".to_string()]
        );
    }

    #[test]
    fn renders_lock_updated_line() {
        assert_eq!(
            render_event(&UseCaseEvent::LockUpdated),
            vec!["flake.lock updated successfully".to_string()]
        );
    }

    #[test]
    fn renders_lock_update_skipped_line() {
        assert_eq!(
            render_event(&UseCaseEvent::LockUpdateSkipped),
            vec!["Skipping flake.lock update (use --update to update)".to_string()]
        );
    }

    #[test]
    fn renders_entering_develop_shell_with_leading_blank_line() {
        assert_eq!(
            render_event(&UseCaseEvent::EnteringDevelopShell),
            vec![String::new(), "Entering nix develop shell...".to_string(),]
        );
    }

    #[test]
    fn renders_running_command_with_argv_joined_by_space() {
        let event = UseCaseEvent::RunningCommand {
            argv: vec!["echo".to_string(), "hi".to_string()],
        };
        assert_eq!(
            render_event(&event),
            vec![String::new(), "Running command: echo hi".to_string(),]
        );
    }

    #[test]
    fn renders_using_existing_flake_line() {
        assert_eq!(
            render_event(&UseCaseEvent::UsingExistingFlake),
            vec!["Using existing flake.nix (--no-regen specified)".to_string()]
        );
    }

    #[test]
    fn renders_running_task_with_description_when_present() {
        let event = UseCaseEvent::RunningTask {
            name: "build".parse().unwrap(),
            description: Some("Compile everything".to_string()),
        };
        assert_eq!(
            render_event(&event),
            vec![
                "Running task: build".to_string(),
                "Description: Compile everything".to_string(),
                String::new(),
            ]
        );
    }

    #[test]
    fn renders_running_task_without_description_line_when_absent() {
        let event = UseCaseEvent::RunningTask {
            name: "build".parse().unwrap(),
            description: None,
        };
        assert_eq!(
            render_event(&event),
            vec!["Running task: build".to_string(), String::new()]
        );
    }

    #[test]
    fn renders_running_task_omits_empty_description() {
        let event = UseCaseEvent::RunningTask {
            name: "build".parse().unwrap(),
            description: Some(String::new()),
        };
        assert_eq!(
            render_event(&event),
            vec!["Running task: build".to_string(), String::new()]
        );
    }

    #[test]
    fn renders_task_list_sorted_with_aligned_descriptions() {
        let event = UseCaseEvent::TaskList(vec![
            TaskSummary {
                name: "build".parse().unwrap(),
                description: Some("Compile everything".to_string()),
            },
            TaskSummary {
                name: "zz".parse().unwrap(),
                description: None,
            },
        ]);
        assert_eq!(
            render_event(&event),
            vec![
                "Available tasks:".to_string(),
                "  build  Compile everything".to_string(),
                "  zz".to_string(),
            ]
        );
    }

    #[test]
    fn renders_task_list_empty_message_when_no_tasks() {
        assert_eq!(
            render_event(&UseCaseEvent::TaskList(Vec::new())),
            vec!["No tasks defined in lazynix.yaml.".to_string()]
        );
    }

    #[test]
    fn renders_no_packages_to_validate_line() {
        assert_eq!(
            render_event(&UseCaseEvent::NoPackagesToValidate),
            vec!["No packages to validate.".to_string()]
        );
    }

    #[test]
    fn renders_validation_report_success_using_domain_formatter() {
        let result = ValidationResult {
            valid_packages: vec!["vim".to_string()],
            errors: vec![],
        };
        let event = UseCaseEvent::ValidationReport {
            result: result.clone(),
            verbose: false,
        };
        let rendered = render_event(&event);
        assert_eq!(rendered.len(), 1);
        assert!(rendered[0].contains("✓"));
        assert!(rendered[0].contains("1 package(s)"));
        assert!(!rendered[0].ends_with('\n'));
    }

    #[test]
    fn renders_validation_report_verbose_appends_debug_details() {
        let result = ValidationResult {
            valid_packages: vec![],
            errors: vec![PackageValidationError::PackageNotFound {
                package: "nonexistent".to_string(),
            }],
        };
        let event = UseCaseEvent::ValidationReport {
            result,
            verbose: true,
        };
        let rendered = render_event(&event);
        assert_eq!(rendered.len(), 1);
        assert!(rendered[0].contains("Verbose Error Details"));
        assert!(rendered[0].contains("PackageNotFound"));
    }

    #[test]
    fn renders_project_initialized_with_next_steps_block() {
        let event = UseCaseEvent::ProjectInitialized {
            config_path: "lazynix.yaml".to_string(),
            flake_path: "flake.nix".to_string(),
        };
        assert_eq!(
            render_event(&event),
            vec![
                "✓ Initialized LazyNix project".to_string(),
                "  - Created: lazynix.yaml".to_string(),
                "  - Created: flake.nix".to_string(),
                String::new(),
                "Next steps:".to_string(),
                "  1. Run 'git add flake.nix lazynix.yaml' to stage the files".to_string(),
                "  2. Edit lazynix.yaml to configure your environment".to_string(),
                "  3. Run 'lnix develop' to generate flake.nix and enter the shell".to_string(),
            ]
        );
    }

    #[test]
    fn renders_search_results_trimming_trailing_newlines() {
        let event = UseCaseEvent::SearchResults("hello 2.12\nvim 9.0\n".to_string());
        assert_eq!(
            render_event(&event),
            vec!["hello 2.12\nvim 9.0".to_string()]
        );
    }

    #[test]
    fn renders_entering_test_run_with_leading_blank_line() {
        assert_eq!(
            render_event(&UseCaseEvent::EnteringTestRun),
            vec![String::new(), "Running tests...".to_string()]
        );
    }

    #[test]
    fn renders_flake_check_up_to_date_as_a_single_success_line() {
        assert_eq!(
            render_event(&UseCaseEvent::FlakeCheckUpToDate),
            vec!["✓ flake.nix is up to date with lazynix.yaml".to_string()]
        );
    }

    #[test]
    fn renders_flake_check_missing_with_a_remediation_hint() {
        assert_eq!(
            render_event(&UseCaseEvent::FlakeCheckMissing),
            vec![
                "✗ flake.nix does not exist".to_string(),
                "  run `lnix generate` to create it".to_string(),
            ]
        );
    }

    #[test]
    fn renders_flake_check_out_of_date_with_the_diff_appended() {
        let event = UseCaseEvent::FlakeCheckOutOfDate {
            diff: "  line 1:\n    expected: a\n    actual:   b".to_string(),
        };
        assert_eq!(
            render_event(&event),
            vec![
                "✗ flake.nix is out of date with lazynix.yaml".to_string(),
                "  run `lnix generate` to regenerate it".to_string(),
                String::new(),
                "  line 1:".to_string(),
                "    expected: a".to_string(),
                "    actual:   b".to_string(),
            ]
        );
    }

    #[test]
    fn renders_flake_check_out_of_date_without_diff_when_empty() {
        let event = UseCaseEvent::FlakeCheckOutOfDate {
            diff: String::new(),
        };
        assert_eq!(
            render_event(&event),
            vec![
                "✗ flake.nix is out of date with lazynix.yaml".to_string(),
                "  run `lnix generate` to regenerate it".to_string(),
            ]
        );
    }

    #[test]
    fn renders_docker_image_lifecycle_and_shell_entry_events() {
        assert_eq!(
            render_event(&UseCaseEvent::PreparingDockerImage),
            vec!["Building and preparing Docker DevShell image (.#docker)...".to_string()]
        );
        assert_eq!(
            render_event(&UseCaseEvent::DockerImagePrepared {
                image_reference: "lazynix-docker-devshell:abc123".parse().unwrap(),
            }),
            vec!["✓ Docker DevShell image ready (lazynix-docker-devshell:abc123)".to_string()]
        );
        assert_eq!(
            render_event(&UseCaseEvent::EnteringDockerDevelopShell),
            vec![
                String::new(),
                "Entering isolated Docker DevShell container...".to_string(),
            ]
        );
    }

    #[test]
    fn progress_and_status_events_target_stderr() {
        let progress_events = [
            UseCaseEvent::ReadingConfig,
            UseCaseEvent::ValidatingConfig,
            UseCaseEvent::GeneratingFlake,
            UseCaseEvent::FlakeGenerated,
            UseCaseEvent::GitIntentToAddApplied {
                paths: vec!["flake.nix".to_string()],
            },
            UseCaseEvent::UpdatingLock,
            UseCaseEvent::LockUpdated,
            UseCaseEvent::LockUpdateSkipped,
            UseCaseEvent::PreparingDockerImage,
            UseCaseEvent::EnteringDevelopShell,
            UseCaseEvent::EnteringDockerDevelopShell,
            UseCaseEvent::RunningCommand {
                argv: vec!["echo".to_string()],
            },
            UseCaseEvent::UsingExistingFlake,
            UseCaseEvent::RunningTask {
                name: "build".parse().unwrap(),
                description: None,
            },
            UseCaseEvent::EnteringTestRun,
        ];
        for event in &progress_events {
            assert_eq!(
                target_stream(event),
                OutputStream::Stderr,
                "expected {event:?} to target stderr"
            );
        }
    }

    #[test]
    fn command_answer_events_target_stdout() {
        let answer_events = [
            UseCaseEvent::TaskList(Vec::new()),
            UseCaseEvent::NoPackagesToValidate,
            UseCaseEvent::ProjectInitialized {
                config_path: "lazynix.yaml".to_string(),
                flake_path: "flake.nix".to_string(),
            },
            UseCaseEvent::SearchResults("vim 9.0".to_string()),
            UseCaseEvent::ValidationReport {
                result: lnix_domain::ValidationResult {
                    valid_packages: vec!["vim".to_string()],
                    errors: Vec::new(),
                },
                verbose: false,
            },
            UseCaseEvent::FlakeCheckUpToDate,
            UseCaseEvent::FlakeCheckOutOfDate {
                diff: String::new(),
            },
            UseCaseEvent::FlakeCheckMissing,
        ];
        for event in &answer_events {
            assert_eq!(
                target_stream(event),
                OutputStream::Stdout,
                "expected {event:?} to target stdout"
            );
        }
    }
}
