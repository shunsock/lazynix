//! Port for making generated files visible to Nix's Git-aware source
//! filtering.
//!
//! Nix refuses to read a file inside a Git work tree that Git does not
//! know about yet ("is not tracked by Git. To make it visible to Nix,
//! run: git add"). Every first `flake.nix` write in a fresh `git init`
//! repository hits this. `git add --intent-to-add` registers the path
//! in the index with no content staged, which satisfies Nix without
//! committing anything or requiring the caller to run `git add`
//! themselves.

/// Outcome of attempting [`GitWorkingTree::track_generated_flake`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum GitTrackOutcome {
    /// Newly registered with `git add --intent-to-add`; worth telling
    /// the user about. Holds the file names that were added, in the
    /// order they were checked.
    Tracked(Vec<String>),
    /// Nothing to do: outside a Git work tree, the files were already
    /// tracked, or `git` itself could not be run. The common case, so
    /// it doubles as this type's default.
    #[default]
    Skipped,
}

/// Registers the workspace's generated `flake.nix` (and `flake.lock`,
/// when present) with Git so Nix can read them.
///
/// Implementations must never fail the caller's command: any problem
/// running `git` (missing binary, not a repository, permission denied)
/// collapses to [`GitTrackOutcome::Skipped`] rather than an error.
pub trait GitWorkingTree {
    fn track_generated_flake(&self) -> GitTrackOutcome;
}
