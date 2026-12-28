//! Per-category error message bodies and the success summary.

use super::super::error::PackageValidationError;
use std::collections::HashMap;

/// Success summary line.
pub(super) fn format_success_message(count: usize) -> String {
    format!("✓ All {} package(s) validated successfully!\n", count)
}

/// Renders every non-empty error category into one combined report.
pub(super) fn format_error_sections(errors: &[PackageValidationError]) -> String {
    let (not_found, arch_unsupported, unfree_denied, version_not_found, unknown) =
        group_errors(errors);

    let mut output = String::new();
    if !not_found.is_empty() {
        output.push_str(&format_package_not_found(&not_found));
        output.push('\n');
    }
    if !arch_unsupported.is_empty() {
        output.push_str(&format_architecture_unsupported(&arch_unsupported));
        output.push('\n');
    }
    if !unfree_denied.is_empty() {
        output.push_str(&format_unfree_license_denied(&unfree_denied));
        output.push('\n');
    }
    if !version_not_found.is_empty() {
        output.push_str(&format_version_not_found(&version_not_found));
        output.push('\n');
    }
    if !unknown.is_empty() {
        output.push_str(&format_unknown(&unknown));
    }
    output
}

type ErrorGroups<'a> = (
    Vec<&'a str>,
    Vec<(&'a str, &'a str)>,
    Vec<&'a str>,
    Vec<(&'a str, &'a str, &'a str)>,
    Vec<(&'a str, &'a str)>,
);

/// Partitions errors by category, borrowing their fields.
fn group_errors(errors: &[PackageValidationError]) -> ErrorGroups<'_> {
    let mut not_found = Vec::new();
    let mut arch_unsupported = Vec::new();
    let mut unfree_denied = Vec::new();
    let mut version_not_found = Vec::new();
    let mut unknown = Vec::new();

    for error in errors {
        match error {
            PackageValidationError::PackageNotFound { package } => not_found.push(package.as_str()),
            PackageValidationError::ArchitectureUnsupported { package, arch } => {
                arch_unsupported.push((package.as_str(), arch.as_str()))
            }
            PackageValidationError::UnfreeLicenseDenied { package } => {
                unfree_denied.push(package.as_str())
            }
            PackageValidationError::VersionNotFound {
                package,
                version,
                message,
            } => version_not_found.push((package.as_str(), version.as_str(), message.as_str())),
            PackageValidationError::UnknownError { package, message } => {
                unknown.push((package.as_str(), message.as_str()))
            }
        }
    }

    (
        not_found,
        arch_unsupported,
        unfree_denied,
        version_not_found,
        unknown,
    )
}

fn format_package_not_found(packages: &[&str]) -> String {
    let mut output = String::new();
    output.push_str("LazyNix Linting Error: PACKAGE_NOT_FOUND\n");
    output.push_str("LazyNix could not find package from registry\n\n");
    for pkg in packages {
        output.push_str(&format!("- {}\n", pkg));
    }
    output.push_str("\nSee: https://search.nixos.org/packages\n");
    output
}

fn format_architecture_unsupported(packages: &[(&str, &str)]) -> String {
    let mut by_arch: HashMap<&str, Vec<&str>> = HashMap::new();
    for (pkg, arch) in packages {
        by_arch.entry(arch).or_default().push(pkg);
    }

    let mut output = String::new();
    for (arch, pkgs) in by_arch {
        output
            .push_str("LazyNix Linting Error: PACKAGE_DOES_NOT_PROVIDE_TO_SELECTED_ARCHITECTURE\n");
        output.push_str(&format!(
            "LazyNix could not find package FOR YOUR ARCHITECTURE ({})\n\n",
            arch
        ));
        for pkg in pkgs {
            output.push_str(&format!("- {}\n", pkg));
        }
        output.push_str("\nSee: https://search.nixos.org/packages\n");
    }
    output
}

fn format_unfree_license_denied(packages: &[&str]) -> String {
    let mut output = String::new();
    output.push_str("LazyNix Linting Error: UNFREE_LICENSE_DENIED\n");
    output.push_str(
        "LazyNix could not evaluate the following package(s) because they have an unfree license and devShell.allowUnfree is not true\n\n",
    );
    for pkg in packages {
        output.push_str(&format!("- {}\n", pkg));
    }
    output
        .push_str("\nSet `devShell.allowUnfree: true` in lazynix.yaml to allow unfree packages.\n");
    output
}

fn format_version_not_found(entries: &[(&str, &str, &str)]) -> String {
    let mut output = String::new();
    output.push_str("LazyNix Linting Error: VERSION_NOT_FOUND\n");
    output.push_str("LazyNix could not resolve pinned version via nix-versions\n\n");
    for (pkg, version, message) in entries {
        output.push_str(&format!("- {} @ {}: {}\n", pkg, version, message));
    }
    output.push_str("\nSee: run `lnix search <package>` or https://github.com/vic/nix-versions\n");
    output
}

fn format_unknown(errors: &[(&str, &str)]) -> String {
    let mut output = String::new();
    output.push_str("LazyNix Linting Error: UNKNOWN_ERROR\n");
    output.push_str("LazyNix encountered unexpected errors\n\n");
    for (pkg, message) in errors {
        output.push_str(&format!("- {}: {}\n", pkg, message));
    }
    output.push('\n');
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_not_found_lists_each_package_and_link() {
        let errors = vec![
            PackageValidationError::PackageNotFound {
                package: "nonexistent1".to_string(),
            },
            PackageValidationError::PackageNotFound {
                package: "nonexistent2".to_string(),
            },
        ];

        let output = format_error_sections(&errors);

        assert!(output.contains("PACKAGE_NOT_FOUND"));
        assert!(output.contains("nonexistent1"));
        assert!(output.contains("nonexistent2"));
        assert!(output.contains("https://search.nixos.org/packages"));
    }

    #[test]
    fn architecture_unsupported_names_package_and_arch() {
        let errors = vec![PackageValidationError::ArchitectureUnsupported {
            package: "chromium".to_string(),
            arch: "aarch64-darwin".to_string(),
        }];

        let output = format_error_sections(&errors);

        assert!(output.contains("ARCHITECTURE"));
        assert!(output.contains("chromium"));
        assert!(output.contains("aarch64-darwin"));
    }

    #[test]
    fn unfree_license_denied_lists_package_and_remediation_hint() {
        let errors = vec![PackageValidationError::UnfreeLicenseDenied {
            package: "terraform".to_string(),
        }];

        let output = format_error_sections(&errors);

        assert!(output.contains("UNFREE_LICENSE_DENIED"));
        assert!(output.contains("terraform"));
        assert!(output.contains("allowUnfree: true"));
    }

    #[test]
    fn combines_distinct_error_categories() {
        let errors = vec![
            PackageValidationError::PackageNotFound {
                package: "pkg1".to_string(),
            },
            PackageValidationError::ArchitectureUnsupported {
                package: "pkg2".to_string(),
                arch: "x86_64-linux".to_string(),
            },
        ];

        let output = format_error_sections(&errors);

        assert!(output.contains("PACKAGE_NOT_FOUND"));
        assert!(output.contains("ARCHITECTURE"));
        assert!(output.contains("pkg1"));
        assert!(output.contains("pkg2"));
    }

    #[test]
    fn unknown_error_includes_package_and_message() {
        let errors = vec![PackageValidationError::UnknownError {
            package: "somepkg".to_string(),
            message: "strange error occurred".to_string(),
        }];

        let output = format_error_sections(&errors);

        assert!(output.contains("UNKNOWN_ERROR"));
        assert!(output.contains("somepkg"));
        assert!(output.contains("strange error"));
    }

    #[test]
    fn version_not_found_lists_each_package_version_and_message() {
        let errors = vec![
            PackageValidationError::VersionNotFound {
                package: "go".to_string(),
                version: "9.9.9".to_string(),
                message: "no matching commit found".to_string(),
            },
            PackageValidationError::VersionNotFound {
                package: "node".to_string(),
                version: "0.0.0".to_string(),
                message: "not in registry".to_string(),
            },
        ];

        let output = format_error_sections(&errors);

        assert!(output.contains("VERSION_NOT_FOUND"), "got: {output}");
        assert!(output.contains("go"), "got: {output}");
        assert!(output.contains("9.9.9"), "got: {output}");
        assert!(output.contains("no matching commit found"), "got: {output}");
        assert!(output.contains("node"), "got: {output}");
        assert!(output.contains("0.0.0"), "got: {output}");
    }
}
