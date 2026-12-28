mod cli_parser;
mod composition;
mod presenter;

use std::process;

use clap::Parser;
use lnix_app::{ApplicationError, Deps};
use lnix_domain::DevShellRuntimeOverride;

use cli_parser::{Cli, Commands, RuntimeSelectionArgs};
use composition::AdapterSet;

fn main() {
    let cli = Cli::parse();
    let adapters = AdapterSet::new(&cli.config_dir);

    match route(cli.command, &adapters.deps()) {
        Ok(code) => {
            if code != 0 {
                process::exit(code);
            }
        }
        Err(e) => {
            eprintln!("Error: {}", e);
            process::exit(1);
        }
    }
}

fn to_runtime_override(args: RuntimeSelectionArgs) -> Option<DevShellRuntimeOverride> {
    if args.docker {
        Some(DevShellRuntimeOverride::Docker)
    } else if args.nix {
        Some(DevShellRuntimeOverride::Nix)
    } else {
        None
    }
}

/// Dispatches the parsed subcommand into its use-case. This is the
/// only place clap types meet the application layer.
fn route(command: Commands, d: &Deps) -> Result<i32, ApplicationError> {
    match command {
        Commands::Init { force } => lnix_app::init(d, force),
        Commands::Update => lnix_app::update(d),
        Commands::Generate { check } => lnix_app::generate(d, check),
        Commands::Develop { update, runtime } => {
            lnix_app::develop(d, update, to_runtime_override(runtime))
        }
        Commands::Test { update, runtime } => {
            lnix_app::test(d, update, to_runtime_override(runtime))
        }
        Commands::Run {
            update,
            no_regen,
            runtime,
            command,
        } => lnix_app::run(d, update, !no_regen, to_runtime_override(runtime), command),
        Commands::Task {
            runtime,
            task_name,
            list,
            args,
        } => {
            let name = if list { None } else { task_name.as_deref() };
            lnix_app::task(d, name, &args, to_runtime_override(runtime))
        }
        Commands::Lint { verbose, arch } => lnix_app::lint(d, verbose, arch.as_deref()),
        Commands::Search {
            package_name,
            version,
            json,
            one,
        } => lnix_app::search(d, &package_name, version.as_deref(), json, one),
    }
}
