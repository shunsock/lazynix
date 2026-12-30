use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "lnix")]
#[command(about = "LazyNix - YAML-to-Nix transpiler for lazy engineers", long_about = None)]
#[command(version)]
pub struct Cli {
    /// Directory containing lazynix.yaml and lazynix-settings.yaml
    ///
    /// Can also be set via LAZYNIX_CONFIG_DIR environment variable.
    /// Defaults to current directory if neither is specified.
    #[arg(
        short = 'C',
        long = "config-dir",
        global = true,
        env = "LAZYNIX_CONFIG_DIR",
        default_value = ".",
        value_name = "DIR"
    )]
    pub config_dir: PathBuf,

    #[command(subcommand)]
    pub command: Commands,
}

/// Mutually-exclusive CLI flags choosing among the runtimes declared under
/// `devShell.runtime` in `lazynix.yaml`.
#[derive(Args, Debug, Clone, Copy, Default)]
pub struct RuntimeSelectionArgs {
    /// Run in a Docker container; `docker` must be declared under `runtime` in lazynix.yaml
    #[arg(long, conflicts_with = "nix")]
    pub docker: bool,

    /// Run on the host via `nix develop`; `nix` must be declared under `runtime` in lazynix.yaml
    #[arg(long, conflicts_with = "docker")]
    pub nix: bool,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Initialize a new LazyNix project with template files
    Init {
        /// Overwrite existing files without prompting
        #[arg(short, long)]
        force: bool,
    },

    /// Generate flake.nix from lazynix.yaml, then update flake.lock, without entering the shell
    Update,

    /// Generate flake.nix from lazynix.yaml without entering the shell
    Generate {
        /// Compare the rendered output against the existing flake.nix
        /// instead of writing it; exits non-zero when missing or stale
        #[arg(long)]
        check: bool,
    },

    /// Generate flake.nix from lazynix.yaml and enter development shell
    Develop {
        /// Update flake.lock before entering the shell
        #[arg(long)]
        update: bool,

        #[command(flatten)]
        runtime: RuntimeSelectionArgs,
    },

    /// Run a command in the development environment
    Run {
        /// Update flake.lock before running the command
        #[arg(long)]
        update: bool,

        /// Skip regenerating flake.nix from lazynix.yaml
        #[arg(long)]
        no_regen: bool,

        #[command(flatten)]
        runtime: RuntimeSelectionArgs,

        /// The command to run in the development environment
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },

    /// Run tests defined in lazynix.yaml
    Test {
        /// Update flake.lock before running tests
        #[arg(long)]
        update: bool,

        #[command(flatten)]
        runtime: RuntimeSelectionArgs,
    },

    /// Run a task defined in lazynix.yaml, or list available tasks
    Task {
        #[command(flatten)]
        runtime: RuntimeSelectionArgs,

        /// Name of the task to run; omit to list available tasks
        task_name: Option<String>,

        /// List available tasks without running one
        #[arg(long)]
        list: bool,

        /// Arguments to pass to the task
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },

    /// Validate packages in lazynix.yaml
    Lint {
        /// Show verbose error details (raw nix eval output)
        #[arg(short, long)]
        verbose: bool,

        /// Override target architecture (e.g., aarch64-darwin, x86_64-linux)
        #[arg(long)]
        arch: Option<String>,
    },

    /// Search for available package versions via nix-versions
    Search {
        /// Package name to search for
        package_name: String,

        /// Version constraint (semver syntax, e.g., ">=1.20,<1.22")
        #[arg(short, long)]
        version: Option<String>,

        /// Output results as JSON
        #[arg(short, long)]
        json: bool,

        /// Show only the latest matching version
        #[arg(short = '1', long)]
        one: bool,
    },
}
