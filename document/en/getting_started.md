# Getting Started

Welcome to LazyNix! This guide will walk you through setting up your first reproducible development environment. By the end, you will have a working project where every team member gets the exact same tools, at the exact same versions, with a single command.

No prior Nix knowledge is required. LazyNix handles the Nix complexity behind the scenes so you can focus on what matters: writing code.

## Installing Nix

LazyNix builds on top of [Nix](https://nixos.org/), a package manager that guarantees reproducible builds. Before using LazyNix, you need Nix installed on your machine.

Visit [nixos.org/download](https://nixos.org/download/) and follow the instructions for your operating system. Once installed, verify it works:

```bash
nix --version
```

You should see something like `nix (Nix) 2.x.x`.

LazyNix uses Nix Flakes, which requires the `flakes` and `nix-command` experimental features to be enabled. Add the following to your Nix configuration file (`~/.config/nix/nix.conf`):

```
experimental-features = nix-command flakes
```

If the file does not exist, create it. After saving, run `nix --version` again to confirm Nix still works. That is all the Nix setup you need. LazyNix takes care of the rest.

## Installing LazyNix

The simplest way to try LazyNix is to run it directly from GitHub without installing anything:

```bash
nix run github:shunsock/lazynix -- --help
```

For everyday use, install LazyNix to your Nix profile so the `lnix` command is always available:

```bash
nix profile install github:shunsock/lazynix
```

Verify the installation:

```bash
lnix --help
```

> **Note:** If you prefer not to install, you can always substitute `lnix` with `nix run github:shunsock/lazynix --` in all commands throughout this guide.

## Creating Your First Project

Navigate to your project directory (or create a new one) and run:

```bash
lnix init
```

This creates two files:

- `lazynix.yaml` --- your environment configuration. This is the only file you edit.
- `flake.nix` --- a generated Nix flake. LazyNix manages this for you.

If you are inside a Git repository, LazyNix also runs
`git add --intent-to-add` on `flake.nix` right after writing it (and
on `flake.lock` once it exists). Nix refuses to read a file a Git work
tree does not know about yet, so without this your very first
`lnix develop`/`run` would fail with "is not tracked by Git". Outside
a Git repository, or once the files are already tracked, this is a
no-op.

Let's look at the generated `lazynix.yaml`:

```yaml
devShell:
  allowUnfree: true
  package:
    stable:
      - name: hello
    unstable: []
    pinned: []
  shellHook:
    - "echo Welcome to LazyNix DevShell!"
```

This is the entire configuration. Let's break down what each field means:

- **`allowUnfree`** --- Nix distinguishes between open-source and proprietary (unfree) packages. Defaults to `true`, which allows proprietary software like VS Code or CUDA toolkits. Set this to `false` to restrict to open-source packages only.
- **`package.stable`** --- Packages sourced from a stable, well-tested snapshot of [nixpkgs](https://github.com/NixOS/nixpkgs) (the Nix package repository). Use this for most tools.
- **`package.unstable`** --- Packages sourced from the latest nixpkgs. Use this when you need a cutting-edge version that has not yet reached the stable channel.
- **`shellHook`** --- Shell commands that run automatically every time you enter the development environment. Useful for printing version info, setting up aliases, or running initialization scripts.

There is no Nix syntax to learn --- just YAML.

The entire `package` section is optional. Omit it for a `devShell`
built only from `env`, `task`, or `shellHook`.

## Customizing Your Environment

Suppose you are starting a Python project with [uv](https://docs.astral.sh/uv/) as the package manager. Open `lazynix.yaml` and replace its contents:

```yaml
devShell:
  allowUnfree: true
  package:
    stable:
      - name: python312
      - name: uv
    unstable: []
    pinned: []
  shellHook:
    - "echo Python $(python --version) ready!"
    - "echo uv $(uv --version) ready!"
```

We put `python312` and `uv` under `package.stable` because these are well-established tools where the stable channel provides exactly what we need. The shell hooks confirm the tools are available each time you enter the environment.

How do you find the right package names? Visit [search.nixos.org](https://search.nixos.org/packages) and search for the tool you need. The package name shown there is exactly what you put in `lazynix.yaml`.

## Entering the Development Environment

Now, enter your configured environment:

```bash
lnix develop
```

LazyNix reads your `lazynix.yaml`, generates a fresh `flake.nix` (overwriting any existing one), and drops you into a shell where Python 3.12 and uv are available. You should see output like:

```
Reading configuration from .
Validating configuration...
Generating flake.nix...
✓ flake.nix generated successfully
Skipping flake.lock update (use --update to update)

Python Python 3.12.x ready!
uv uv 0.x.x ready!
```

Every developer on your team who runs `lnix develop` gets the same Python version, the same uv version, every time. No more "works on my machine" problems.

To update pinned package versions, add the `--update` flag:

```bash
lnix develop --update
```

This refreshes `flake.lock` --- a lock file that pins the exact version of every package. Without `--update`, LazyNix uses the versions recorded in `flake.lock`, ensuring that every developer gets identical tools. With `--update`, it pulls in the latest versions from nixpkgs.

> **Important:** `lnix develop` regenerates `flake.nix` from `lazynix.yaml` every time it runs. If you have manually edited `flake.nix`, those changes will be overwritten. See [Philosophy](./philosophy.md) for more on this design decision and how to migrate to pure Nix when you are ready.

## Generating flake.nix Only

Sometimes you want to regenerate `flake.nix` without entering a shell, running a command, or touching `flake.lock` — for example, when validating that `lazynix.yaml` still produces a valid flake in CI, or when reviewing the effect of an edit before committing it.

```bash
lnix generate
```

This reads your `lazynix.yaml`, writes the resulting `flake.nix`, and exits. When your configuration has no `pinned` packages, `generate` runs entirely offline — it never spawns a Nix subprocess, so it works even without Nix installed.

### Checking flake.nix Is Up To Date

A team sharing a repository can forget to regenerate and commit `flake.nix` after editing `lazynix.yaml`, so `flake.nix` drifts from what the config would actually produce. `lnix generate --check` renders `flake.nix` in memory, compares it against the file on disk, and never writes:

```bash
lnix generate --check
```

It exits `0` when the two match, and `1` with a message naming the first differing lines when `flake.nix` is stale or missing — exactly the signal a CI job needs to fail the pull request. Pinned packages are resolved the same way a regular `generate` resolves them, so a `--check` run that hits the `flake.nix` cache makes no network call either.

Add it as a CI job so nobody can merge a `lazynix.yaml` edit without the matching `flake.nix`:

```yaml
jobs:
  check-flake:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: cachix/install-nix-action@v31
      - run: nix run github:shunsock/lazynix -- generate --check
```

## Running Commands

Sometimes you do not need a full interactive shell. You just want to run a single command inside the environment. That is what `lnix run` is for:

```bash
lnix run -- python -c "print('Hello from LazyNix!')"
```

The `--` separates LazyNix flags from the command you want to run. Everything after `--` is executed inside the Nix development environment.

## Defining Tasks

For commands you run repeatedly, you can define named tasks in `lazynix.yaml`:

```yaml
devShell:
  allowUnfree: true
  package:
    stable:
      - name: python312
      - name: uv
    unstable: []
    pinned: []
  shellHook:
    - "echo Python $(python --version) ready!"

  task:
    test:
      description: "Run the test suite"
      commands:
        - "python -m pytest"
    fmt:
      description: "Format code"
      commands:
        - "uv run ruff format ."
```

Then run a task by name:

```bash
lnix task test
lnix task fmt
```

Tasks run sequentially inside the development environment, so all your declared packages are available.

Forgot which tasks exist? Run `lnix task` with no name (or `lnix task --list`) to print every declared task, sorted by name, with its description, without entering the Nix shell:

```text
$ lnix task
Available tasks:
  fmt    Format code
  test   Run the test suite
```

A typo'd task name also lists every declared task in its error message, e.g. `lnix task tset` lists `fmt` and `test`.

## Running Tests

If your project has test commands, you can define them directly in `lazynix.yaml` using the `test` field:

```yaml
devShell:
  package:
    stable:
      - name: python312
      - name: uv
    unstable: []
    pinned: []

  test:
    - "python -m pytest"
    - "python -m mypy src/"
```

Then run all tests with:

```bash
lnix test
```

This enters the development environment and executes each test command sequentially. If any command fails, `lnix test` exits with a non-zero status code.

The difference between `test` and `task` is intent: `test` is a flat list of commands designed for CI pipelines and pre-commit checks, while `task` defines named, reusable workflows with descriptions and argument interpolation.

## Validating Your Configuration

Before committing your configuration, you can verify that all declared packages actually exist in nixpkgs:

```bash
lnix lint
```

This checks each package using `nix eval` and reports any that cannot be found. It catches typos and non-existent package names before they cause a confusing error at build time.

`lint` also enforces `devShell.allowUnfree`: if it is `false` and a declared package (e.g. `terraform`, `vscode`) has an unfree license, `lint` reports it as a `UNFREE_LICENSE_DENIED` error instead of passing, matching the failure `lnix develop` would hit.

## Pinning Package Versions

Sometimes the `stable` or `unstable` channel does not give you the exact version you need. For example, your team may want to standardize on Go 1.21.13 to match a production CI image, even after nixpkgs stable has moved on to a newer release. The `pinned` field solves this by fixing an individual package to a specific version, independent of the channels.

Here is how to pin Go 1.21.13:

1. Discover which versions are available (see the next section for details):

```bash
lnix search go -v '>=1.21,<1.22'
```

2. Add the version you want under `devShell.package.pinned`:

```yaml
devShell:
  package:
    stable:
      - name: python312
    pinned:
      - name: go
        version: "1.21.13"
```

3. Run `lnix develop`. LazyNix invokes `nix-versions` to look up the nixpkgs commit hash (a 7-digit short SHA) and Nix attribute path for that version, expands the short SHA into a 40-digit full SHA via the Devbox v1 resolve API, then embeds the full SHA into the generated `flake.nix` as its input URL. Subsequent runs re-encode the same (name, version) pair with the writer's naming scheme and match it against the `url` / `buildInputs` lines already in `flake.nix`, so `nix-versions` and Devbox are called at most once per (name, version) pair. `lazynix.yaml` itself stays untouched — the `flake.nix` **is** the cache.

Every developer on your team gets exactly Go 1.21.13, without any drift or repeated network lookups.

> **Note:** Declare each package only once. Listing the same name in more than one of `stable`, `unstable`, and `pinned` (or pinning it twice) is rejected with a validation error, because `buildInputs` order would otherwise decide which version ends up on `PATH`.

> **Note:** `lnix lint` validates `stable`, `unstable`, **and** `pinned` packages. For each `pinned` entry, `lint` additionally asks `nix-versions` whether the requested version can still be resolved — so a typo in the version constraint is caught before the next `lnix develop`. This check bypasses the `flake.nix` cache, so it may also call the Devbox v1 resolve API on every `lint` run.

## Searching for Available Versions

Before pinning a package, you need to know which versions are actually available in nixpkgs. That is what `lnix search` is for.

Show every known version of a package as a table:

```bash
lnix search go
```

Filter with a semver constraint:

```bash
lnix search go -v '>=1.21,<1.22'
```

Get machine-readable output — useful in scripts and CI. `--one` returns only the newest matching entry:

```bash
lnix search go --json --one
```

The typical workflow is: run `lnix search` to discover an exact version, then paste it into `devShell.package.pinned` as described in the previous section.

## Updating flake.lock

`lnix develop --update` refreshes `flake.lock` and then enters the shell. When you only want to update the lock file — for example, in CI where you commit lock changes without ever entering the dev shell — use `lnix update` instead:

```bash
lnix update
```

This first regenerates `flake.nix` from `lazynix.yaml` (so it works even when `flake.nix` was never committed, or your editor only changed `lazynix.yaml`), then runs `nix flake update` and exits. It is a lightweight command that does not spawn an interactive shell or start any long-running process, so it fits naturally into automated pipelines and pre-commit hooks.

Use `lnix develop --update` when you want to update the lock and start working immediately. Use `lnix update` when the lock refresh itself is the whole task.

## Loading Environment Variables

Real projects need environment variables --- API keys, `PYTHONPATH` overrides, feature flags. `devShell.env` lets you load them from `.env` files, define them directly in `lazynix.yaml`, or both:

```yaml
devShell:
  package:
    stable:
      - name: python312

  env:
    dotenv:
      - .env
      - path: .env.local
        optional: true

    envvar:
      - name: PYTHONPATH
        value: ./src
      - name: LOG_LEVEL
        value: info
```

- **`env.dotenv`** --- a list of `.env` files to load, in order. Later files override earlier ones, so a gitignored `.env.local` can override values committed in `.env`. A plain entry (`- .env`) is required: validation fails if the file is missing. Use the `{path, optional: true}` form for a file that may not exist yet, such as a gitignored `.env.local` on a fresh clone.
- **`env.envvar`** --- variables defined directly in `lazynix.yaml`, each with a `name` and `value`. Use this for values that are the same for every developer and do not need a `.env` file. Each value is emitted as `export NAME="value"`, with `\`, `"`, and `` ` `` escaped automatically, so values containing spaces or shell metacharacters (e.g. `value: "postgres://u:p@h/db?a=1&b=2"`) are passed through intact. `$` is left alone, so `$VAR`-style expansion still works (e.g. `value: $PWD/bin:$PATH`).

Both sources feed the same environment, so variables from `env.dotenv` and `env.envvar` are available together whenever you run `lnix develop`, `lnix run`, or `lnix test` --- each of these regenerates `flake.nix` from your current `lazynix.yaml` before running. `lnix run --no-regen` skips that regeneration, and `lnix task` never regenerates `flake.nix` at all, so after changing `env` run `lnix generate` (or a regenerating `lnix develop`/`lnix run`) once first, or the command will still see the previous environment.

## Loading Shell Aliases

Shell aliases like `alias ll='ls -la'` are convenient, but keeping them inline inside `shellHook` mixes concerns. `devShell.shellAlias` lets you point at one or more external alias files, and LazyNix extracts every `alias …` line and evaluates them when the dev shell starts.

```yaml
devShell:
  package:
    stable:
      - name: bash
  shellAlias:
    - ./aliases.sh
    - ~/.bash_aliases
```

Path resolution happens at shell start-up, not at flake-generation time:

- Relative paths (e.g. `./aliases.sh`) resolve against `$PWD`.
- `~/` expands to `$HOME`.
- Absolute paths are used as-is.

If a referenced file does not exist at start-up, LazyNix silently skips it — so you can list optional personal alias files (like `~/.bash_aliases`) without breaking teammates who do not have them.

Only lines matching `alias NAME=...` are extracted, even when
indented; shell functions and any other code in the file are ignored.

In interactive bash, aliases are loaded with `eval` as before. In addition, each loaded alias is written as an executable wrapper script at `$PWD/.lazynix/aliases/bin/<alias name>`, and that directory is prepended to `$PATH`. This makes aliases usable where bash would not expand them:

- `lnix run -- <alias> [args...]` works (for example, `alias myalias='echo hello from myalias'` followed by `lnix run -- myalias arg1 arg2` prints `hello from myalias arg1 arg2`).
- `lnix task` and `lnix test` can use aliases.
- `lnix run -- zsh` and `lnix run -- fish` can use aliases, because those shells do not inherit bash's alias table but do inherit `$PATH`.
- Under direnv, the `$PATH` change is carried over, but the bash alias definitions themselves are not.
- Variables such as `$USER` in an alias value are expanded when the alias runs, not when the wrapper is generated.
- An alias that shadows its own command (`alias ls='ls --color=auto'`) does not recurse; the wrapper removes only its own directory from `$PATH` before running the real command. Each wrapper uses the absolute path of bash as its shebang, so an alias named `bash` or `sh` does not recurse either.
- If `.lazynix/aliases/bin` is not writable (for example a read-only mount), the wrappers are skipped silently and `$PATH` is left unchanged.

Add `.lazynix/` to your project's `.gitignore`, since it is generated in your project root.

Known limitations:

1. An alias that refers to another `shellAlias` alias (e.g. `alias ll='la -la'` with `la` also defined) fails with `la: command not found` via the wrapper. Interactive bash still resolves it as before.
2. Aliases that use shell builtins (`cd`, `export`, `pushd`, ...) run in a separate process, so they do not change the calling shell's state. They still work in interactive bash.
3. An alias value with an unbalanced quote fails with `unexpected EOF`, both in the wrapper and in native bash alias expansion.
4. Wrappers are created only for alias names matching `[A-Za-z_][A-Za-z0-9_+-]*` (start with a letter or underscore; letters, digits, `_`, `+` and `-` only). Names such as `.`, `..`, a leading dot, or a leading digit get no wrapper; interactive bash still loads them as before.
5. If you alias an interpreter LazyNix itself shells out to (`bash` for `lnix test`, `sh` for `lnix task`), that one invocation sees none of your other aliases: the wrapper must drop its whole directory from `$PATH` to avoid recursing into itself, which also hides every other wrapper for that call. Interactive bash is unaffected.

## What You Have Learned

In this guide, you have:

- Installed Nix, the only prerequisite
- Created a LazyNix project with `lnix init`
- Configured a Python development environment in `lazynix.yaml`
- Entered the environment with `lnix develop`
- Regenerated `flake.nix` alone, without a shell or Nix subprocess, with `lnix generate`
- Run commands with `lnix run` and defined reusable tasks
- Validated your configuration with `lnix lint`
- Pinned an individual package to a specific version with `devShell.package.pinned`, letting LazyNix embed the resolved nixpkgs commit into the generated `flake.nix`
- Discovered available versions with `lnix search`
- Refreshed `flake.lock` in isolation with `lnix update`
- Loaded environment variables from `.env` files and inline YAML with `devShell.env`
- Loaded shell aliases from external files with `devShell.shellAlias`

## Next Steps

- Read [Philosophy](./philosophy.md) to understand the design decisions behind LazyNix
- Read [System Architecture](./system_architecture.md) to learn how LazyNix is built internally
- Explore the [examples](../../examples/) directory for more configuration patterns
