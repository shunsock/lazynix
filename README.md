<p align="center">
  <img width="512" height="256" alt="LazyNix Logo" src="./logo.png" />
</p>
<p align="center">
  <em>Providing reproducible environments for all developers</em>
</p>

## Why LazyNix?

LazyNix makes Nix development environments accessible through simple YAML configuration.

- 🚀 **Simple**: Write YAML instead of Nix expressions
- 🔄 **Reproducible**: Powered by Nix flakes for deterministic builds
- 🎯 **Focused**: Designed for DevShell only - when you need more, just use the generated `flake.nix`

## Installation

### 📋 Pre-Requirements

We recommend using [Nix](https://nixos.org/) to install LazyNix. If you don't have Nix installed yet, get it from [nixos.org/download](https://nixos.org/download/).

Alternatively, you can use pre-built binaries from the release page or build from source.

### ⚡ No Installation Required

Try LazyNix without installing anything. Run it directly from GitHub using `nix run`:

```bash
# Display help
nix run github:shunsock/lazynix -- --help

# Initialize a new project
nix run github:shunsock/lazynix -- init

# Enter development environment
nix run github:shunsock/lazynix -- develop
```

### ❄️ Install to Profile

For permanent installation, add LazyNix to your Nix profile:

```bash
# Install from GitHub
nix profile install github:shunsock/lazynix

# Then use the lnix command directly
lnix --help
lnix init
lnix develop
```

### 📦 Pre-built Binaries

Download platform-specific binaries from [GitHub Releases](https://github.com/shunsock/lazynix/releases).

#### 🐧 Linux x86_64

```bash
curl -L -o lnix https://github.com/shunsock/lazynix/releases/latest/download/lnix-x86_64-linux
chmod +x lnix
sudo mv lnix /usr/local/bin/
```

#### 🐧 Linux ARM64

```bash
curl -L -o lnix https://github.com/shunsock/lazynix/releases/latest/download/lnix-aarch64-linux
chmod +x lnix
sudo mv lnix /usr/local/bin/
```

#### 🍎 macOS Apple Silicon

```bash
curl -L -o lnix https://github.com/shunsock/lazynix/releases/latest/download/lnix-aarch64-darwin
chmod +x lnix
sudo mv lnix /usr/local/bin/
```

### 🔨 Build from Source

Clone the repository and build using Nix:

```bash
# Clone the repository
git clone https://github.com/shunsock/lazynix.git
cd lazynix

# Build with Nix
nix build

# Run the built binary
./result/bin/lnix --help
```

## Quick Start

### Initialize a New Project

Create a new LazyNix configuration in your project directory:

```bash
lnix init
```

This creates two files:
- 📝 `lazynix.yaml` - Your environment configuration (edit this)
- ⚙️ `flake.nix` - Generated Nix flake (auto-generated, don't edit)

Inside a Git repository, LazyNix also runs `git add --intent-to-add`
on `flake.nix` (and `flake.lock`, once it exists) right after writing
them. Nix otherwise refuses to read a file a Git work tree doesn't
know about yet, which would make the very first `lnix run`/`develop`
after `init` fail with "is not tracked by Git". This is a no-op
outside a Git repository, when the files are already tracked, or when
`git` itself isn't installed.

### Configure Your Environment

Edit `lazynix.yaml` to specify your development tools. Find packages at [search.nixos.org](https://search.nixos.org/packages).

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

  env:
    # Load from .env files. Plain entries are required: a missing file
    # fails validation. Use `{path, optional: true}` for a file that may
    # not exist yet, such as a gitignored .env.local.
    dotenv:
      - .env
      - path: .env.local
        optional: true

    # Define variables directly
    envvar:
      - name: PYTHONPATH
        value: ./src
      - name: DEBUG
        value: "true"
```

Each `envvar.value` is emitted as `export NAME="value"`: `\`, `"`, and
`` ` `` are escaped automatically, so values containing spaces or shell
metacharacters (e.g. `value: "postgres://u:p@h/db?a=1&b=2"`) are passed
through intact. `$` is left alone, so `$VAR`-style expansion still
works (e.g. `value: $PWD/bin:$PATH`).

`devShell.package` is optional; omit it entirely for a shell built only
from `env`, `task`, or `shellHook` (e.g. `devShell: {shellHook: [...]}`).

### Enter the Development Environment

Activate your configured environment:

```bash
lnix develop
```

LazyNix will automatically:
1. 📖 Read your `lazynix.yaml` configuration
2. 🔧 Generate the `flake.nix` file
3. 🔒 Update `flake.lock` with pinned dependencies (with `--update`)
4. 🚀 Enter the Nix development shell with all specified packages

### 🐚 Using zsh/fish, or direnv

`lnix develop` always drops you into `bash`. This is a `nix develop` limitation,
not a LazyNix one: `nix develop` runs the generated `shellHook` through `bash`
regardless of your `$SHELL`, so there is no `lazynix.yaml` setting that changes
it.

If you use `zsh` or `fish` as your interactive shell, run your shell through
`lnix run` instead of `lnix develop`. `lnix run` still regenerates `flake.nix`
and runs the same `shellHook` (dotenv files, `envvar`, your own `shellHook`
lines) before handing control to the command you give it, so exported
variables are identical — only the shell that stays open differs:

```bash
lnix run -- zsh
lnix run -- fish
```

Add `--no-regen` to skip regenerating `flake.nix` when you already know it is
up to date (e.g. a tight edit/reload loop).

`shellAlias` works here too. Besides loading each alias into bash, LazyNix
writes it as an executable wrapper under `.lazynix/aliases/bin` and prepends
that directory to `$PATH`. `zsh` and `fish` do not inherit bash's alias table,
but they do inherit `$PATH`, so your aliases run as ordinary commands. See
[Shell Aliases](#-shell-aliases) for details and limitations.

If you use [direnv](https://direnv.net/), a LazyNix project is a regular Nix
flake and needs no LazyNix-specific setup. Generate `flake.nix` once, then
point direnv at it:

```bash
lnix generate
echo 'use flake' > .envrc
direnv allow
```

Once allowed, `cd`-ing into the project loads `envvar`, `dotenv`, and
`shellHook` the same way `lnix develop` does, straight into your own shell —
re-run `lnix generate` (or `lnix update`) after editing `lazynix.yaml` so
direnv picks up the regenerated flake.

direnv carries over the `$PATH` change made by the `shellHook`, but not the
bash alias definitions themselves.

### 📝 Generate `flake.nix` Only

Regenerate `flake.nix` from `lazynix.yaml` without entering a shell or running any commands:

```bash
lnix generate
```

Handy for CI validation, applying edits to `lazynix.yaml`, or preparing to migrate to Pure Nix. When no pinned packages are configured, this runs fully offline without invoking Nix.

### ✅ Check `flake.nix` Is Up To Date (CI)

`lnix generate --check` renders `flake.nix` in memory and compares it against the file on disk, without writing anything. It exits `0` when they match and `1` when `flake.nix` is missing or stale, so a CI job can fail a pull request where someone edited `lazynix.yaml` but forgot to regenerate and commit `flake.nix`:

```bash
lnix generate --check
```

```text
✗ flake.nix is out of date with lazynix.yaml
  run `lnix generate` to regenerate it

  line 12:
    expected: buildInputs = [ pkgs.bash pkgs.vim ];
    actual:   buildInputs = [ pkgs.bash ];
```

Pinned packages are resolved the same way as a regular `generate`: the existing `flake.nix` is read as the resolution cache first, so a cached `--check` run makes no network call either.

A minimal GitHub Actions job:

```yaml
jobs:
  check-flake:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: cachix/install-nix-action@v31
      - run: nix run github:shunsock/lazynix -- generate --check
```

## Commands Reference

LazyNix ships nine subcommands. All commands accept the global flags
described below.

| Subcommand | Description | Flags |
|-----------|-------------|-------|
| `init` | Create `lazynix.yaml` and `flake.nix` from templates | `--force` (`-f`) — overwrite existing files |
| `update` | Regenerate `flake.nix` from `lazynix.yaml`, then update `flake.lock`, without entering a shell | — |
| `generate` | Regenerate `flake.nix` from `lazynix.yaml` without entering the shell | `--check` (compare against the existing `flake.nix` instead of writing; exits `1` when missing or stale) |
| `develop` | Generate `flake.nix` and enter development shell | `--update` (update `flake.lock` first), `--docker`, `--nix` |
| `run [--] <command>...` | Run a single command inside the dev environment | `--update`, `--no-regen` (skip regenerating `flake.nix`), `--docker`, `--nix` |
| `test` | Run test commands defined under `devShell.test:` | `--update`, `--docker`, `--nix` |
| `task [name] [args...]` | Run a named task from `devShell.task:`; trailing args expand into `{{.CLI_ARGS}}`. Omit `name` (or pass `--list`) to print the available tasks and their descriptions | `--list` (print tasks without running one), `--docker`, `--nix` |
| `lint` | Validate every declared package (stable + unstable + pinned) via `nix eval`, honoring `devShell.allowUnfree`, and verify pinned versions can still be resolved | `--verbose` (`-v`), `--arch <target>` |
| `search <package>` | Look up available versions via `nix-versions` | `--version <semver>` (`-v`), `--json` (`-j`), `--one` (`-1`) |

### Global Flags

- `-C, --config-dir <DIR>` — directory containing `lazynix.yaml` and
  `lazynix-settings.yaml` (env: `LAZYNIX_CONFIG_DIR`, default: current
  directory)
- `--version` — print the CLI version and exit

### Exit Codes and Notes

- `lint` exits with code `1` when any package fails validation, otherwise `0`.
- `generate --check` exits with code `1` when `flake.nix` is missing or out of
  date, otherwise `0`; it never writes `flake.nix`.
- `run`, `task`, and `test` propagate the exit code of the underlying
  child process.
- `lint` validates `stable`, `unstable`, and `pinned` packages. For
  each `pinned` entry, `lint` also asks `nix-versions` whether the
  requested version can still be resolved, catching typos in the
  version constraint before the next `lnix develop`. This check always
  re-resolves through the resolver rather than reading the `flake.nix`
  cache, so it may also reach the Devbox v1 resolve API on every
  `lint` run.
- `lint` evaluates each package with the same `devShell.allowUnfree`
  policy `lnix develop` would use: with `allowUnfree: false` (see
  below), a package with an unfree license is reported as a
  `UNFREE_LICENSE_DENIED` lint error instead of passing silently.

## Configuration

### Custom Config Directory

By default, LazyNix looks for `lazynix.yaml` and `lazynix-settings.yaml` in the current directory. You can customize this location using either a CLI flag or environment variable.

#### Methods

**1. CLI Flag (Recommended for one-off usage)**

Use the `--config-dir` flag (or `-C` short form) before the subcommand:

```bash
lnix --config-dir ./configs develop
lnix -C ./configs develop  # Short form
```

**2. Environment Variable (Recommended for persistent setup)**

Set the `LAZYNIX_CONFIG_DIR` environment variable:

```bash
LAZYNIX_CONFIG_DIR=./configs lnix develop

# Or export for the entire session
export LAZYNIX_CONFIG_DIR=./configs
lnix init
lnix develop
```

## Advanced Configuration

### 📋 Settings File (Optional)

LazyNix supports an optional `lazynix-settings.yaml` file for system-level customization. This file is completely optional - LazyNix works perfectly without it using sensible defaults.

**When to use settings:**
- Override nixpkgs versions (use older/newer packages)

### 🎛️ Override Nixpkgs Channels

By default, LazyNix uses `nixos-26.05` for stable packages and
`nixos-unstable` for unstable packages. Each channel can be
overridden independently in `lazynix-settings.yaml`, e.g. to pin a
fork or a different branch:

```yaml
# lazynix-settings.yaml
override-stable-package: "github:myorg/nixpkgs/custom-branch"
override-unstable-package: "github:myorg/nixpkgs/custom-unstable"
```

Both settings are optional and independent: setting one does not
affect the other, and both also apply to the Docker image
(`packages.docker`), which imports the same `nixpkgs` /
`nixpkgs-unstable` flake inputs.

### 📌 Version Pinning

The `devShell.package.pinned` list lets you pin a package to an exact
version, resolved through `nix-versions` and locked into the generated
flake. This is the recommended way to control language runtimes such
as `go`, `node`, or `python` down to the patch level.

Workflow:

1. Find a candidate version:

   ```bash
   lnix search go -v '>=1.21,<1.22'
   ```

2. Add the resolved name and version to `lazynix.yaml`:

   ```yaml
   devShell:
     package:
       stable:
         - name: python312
       pinned:
         - name: go
           version: "1.21.13"
   ```

3. Run `lnix develop` (or `run`/`test`). LazyNix asks `nix-versions`
   for the `nixpkgs` commit that ships the requested version (a
   7-digit short SHA), expands it to the 40-digit full SHA via the
   Devbox v1 resolve API, then embeds that full SHA into the
   generated `flake.nix` as its input URL. Subsequent runs re-encode
   the same `(name, version)` with the writer's naming scheme and
   match it against the `url` / `buildInputs` lines already in
   `flake.nix`, skipping the resolver call — the `flake.nix` **is**
   the cache. `lazynix.yaml` is never touched.

   A loose `version` such as `"3.11.x"` or `"18.x"` also works:
   `nix-versions` resolves it to a concrete version (e.g. `3.11.9`),
   and that concrete version — not the loose string you wrote — is
   what's sent to the Devbox resolve API and embedded in `flake.nix`.

#### ⛔ Each package may be declared only once

`buildInputs` ordering — not which section you wrote it in — would
decide which entry wins on `PATH` when the same package name appears
more than once (e.g. pinned `go` *and* stable `go`, or two `pinned`
entries for `go` at different versions), so a pin could be silently
shadowed. LazyNix therefore rejects such configs: `lnix generate`,
`develop`, `run`, `test`, `task`, and `lint` fail before touching
`flake.nix` or invoking Nix:

```text
Package 'go' is declared more than once (stable, pinned@1.21.13); keep exactly one declaration so the intended version is the one on PATH
```

Remove the unwanted entry (or the duplicate `pinned` version) so only
one declaration of the package remains.

### 🔤 Shell Aliases

Alias definitions can be sourced from external files via
`devShell.shellAlias`. Each entry is a path — relative, absolute, or
`~`-prefixed — to a shell script whose alias definitions will be
loaded into the dev shell.

```yaml
devShell:
  allowUnfree: true
  package:
    stable:
      - name: bash
  shellAlias:
    - ./aliases.sh
    - ~/.bash_aliases
    - /etc/aliases.sh
```

Relative paths are resolved against `$PWD`; `~` is expanded to the
user's home directory; absolute paths are used as-is.

Only lines matching `alias NAME=...` are loaded (indentation is
allowed); shell functions and any other code in the file are ignored.

In interactive bash, aliases are loaded with `eval` as before. In addition,
each loaded alias is written as an executable wrapper script at
`$PWD/.lazynix/aliases/bin/<alias name>`, and that directory is prepended to
`$PATH`. Aliases therefore also work where bash would not expand them:

```bash
# alias myalias='echo hello from myalias'
lnix run -- myalias arg1 arg2   # prints: hello from myalias arg1 arg2
lnix run -- zsh                 # aliases are usable inside zsh / fish too
```

- `lnix run -- <alias> [args...]`, `lnix task`, and `lnix test` can use aliases.
- Variables such as `$USER` in an alias value are expanded when the alias
  runs, not when the wrapper is generated.
- An alias that shadows its own command (`alias ls='ls --color=auto'`) does
  not recurse; the wrapper removes only its own directory from `$PATH` before
  running the real command. Each wrapper uses the absolute path of bash as its
  shebang, so an alias named `bash` or `sh` does not recurse either.
- If `.lazynix/aliases/bin` is not writable (e.g. a read-only mount), the
  wrappers are skipped silently and `$PATH` is left unchanged.
- Add `.lazynix/` to your project's `.gitignore`, since it is generated in
  your project root.

Known limitations of the wrappers (interactive bash is unaffected by 1, 2, 4 and 5):

1. An alias that refers to another `shellAlias` alias (e.g. `alias ll='la -la'`
   with `la` also defined) fails with `la: command not found` via the wrapper.
   Interactive bash still resolves it as before.
2. Aliases that use shell builtins (`cd`, `export`, `pushd`, ...) run in a
   separate process, so they do not change the calling shell's state.
3. An alias value with an unbalanced quote fails with `unexpected EOF`, both
   in the wrapper and in native bash alias expansion.
4. Wrappers are created only for alias names matching
   `[A-Za-z_][A-Za-z0-9_+-]*` (start with a letter or underscore; letters,
   digits, `_`, `+` and `-` only). Names such as `.`, `..`, a leading dot, or
   a leading digit get no wrapper; interactive bash still loads them as before.
5. If you alias an interpreter LazyNix itself shells out to (`bash` for
   `lnix test`, `sh` for `lnix task`), that one invocation sees none of your
   other aliases: the wrapper must drop its whole directory from `$PATH` to
   avoid recursing into itself, which also hides every other wrapper for
   that call. Interactive bash is unaffected.

### 🧩 Tasks and Tests

Two related sections describe reusable commands that run inside the
dev shell:

- `devShell.test` — a flat list of shell commands. `lnix test` runs
  every command in order, tallies how many passed and failed, and
  exits with a non-zero status code if any command failed. Use this
  for smoke tests you want to run without remembering a task name.
- `devShell.task` — a named map of workflows, each with an optional
  `description` and a list of `commands`. Run a task with
  `lnix task <name>`. Any trailing arguments are substituted into the
  `{{.CLI_ARGS}}` placeholder inside the task's commands, so a single
  task can accept variable arguments. If you pass trailing arguments to
  a task whose commands have no `{{.CLI_ARGS}}` placeholder, `lnix`
  prints a warning and runs the commands unchanged — the arguments are
  not silently dropped.

```yaml
devShell:
  allowUnfree: true
  package:
    stable:
      - name: python312
      - name: uv

  task:
    fmt:
      description: "Format Python sources"
      commands:
        - "uv run ruff format ."
    review:
      description: "Run a specific pytest, forwarded via CLI_ARGS"
      commands:
        - "uv run pytest {{.CLI_ARGS}}"

  test:
    - "uv run pytest"
    - "uv run mypy src/"
```

Example invocations:

```bash
lnix task fmt
lnix task review tests/test_api.py::test_auth   # expands into {{.CLI_ARGS}}
lnix test
```

Run `lnix task` with no name (or `lnix task --list`) to print the available tasks sorted by name, together with their descriptions, without reading any Nix state:

```text
Available tasks:
  fmt      Format Python sources
  review   Run a specific pytest, forwarded via CLI_ARGS
```

`lnix task <typo>` includes the same list in its error message, so a misspelled task name is easy to correct.

### 🐳 Docker Isolation

Every generated `flake.nix` includes both `devShells.default` (Nix native)
and `packages.docker` (an OCI/Docker image built with
`dockerTools.buildLayeredImage` bundling your declared packages and
shell hook). You can isolate execution inside a Docker container either
per command with `--docker` or by setting `devShell.runtime: docker` in
`lazynix.yaml`.

```yaml
devShell:
  allowUnfree: true
  runtime: docker          # "nix" (default) or "docker"
  docker:
    os: linux              # currently "linux" only
    arch: x86_64           # optional: "x86_64" ("amd64") or "aarch64" ("arm64")
    workdir: /workspace    # container workdir and workspace mount point
    network: bridge        # e.g. "none" for full network isolation
    ports:
      - "127.0.0.1:8080:8080"
  package:
    stable:
      - name: python312
      - name: uv
```

Switch runtimes on the fly with CLI flags (CLI flags take precedence over
`lazynix.yaml`):

```bash
lnix develop --docker          # enter an isolated Docker DevShell
lnix run --docker -- pytest    # run a command inside the container
lnix test --docker             # run declared tests inside the container
lnix develop --nix             # override `runtime: docker` back to native Nix
```

> **Notes:**
> - **macOS / Darwin & cross-architecture builds:** Image assembly
>   (`dockerTools.buildLayeredImage`), helper scripts, and static base
>   files run on the host system, while container binaries are fetched
>   from the target Linux package set. When all declared Linux packages
>   are available in the Nix binary cache, images build directly on macOS
>   (or cross-architecture Linux) without a Linux builder. A configured
>   Nix Linux builder (such as OrbStack, Determinate Nix, or
>   `nix.linux-builder`) is only needed when building uncached Linux
>   packages (e.g., unfree packages not cached by Hydra) from source.
> - **`mkShell` `setupHook`s:** `dockerTools.buildLayeredImage` merges
>   package trees via `symlinkJoin` rather than running Nix `stdenv`
>   build-time `setupHook`s (e.g. automatic `PKG_CONFIG_PATH` or
>   `python3Packages.*` `PYTHONPATH` population); export such variables
>   explicitly via `devShell.env.envvar` or `shellHook` when needed.
> - **`ports` with `network: none` or `host`:** Docker discards published
>   ports in these modes (`none` has no network; `host` shares the host's
>   network stack, so ports are reachable without mapping). LazyNix prints a
>   warning when `docker.ports` is set together with either mode.

## Design Philosophy

### ✅ What LazyNix Does

- **Reproducible Development Environments**: Consistent, shareable dev setups
- **Simple Configuration Interface**: YAML instead of Nix expressions

### ❌ What LazyNix Doesn't Do

- **Cover All Nix Features**: No build definitions, overlays, or modules
- **Replace Nix**: It's a thin layer on top of Nix flakes
- **Manage System Configuration**: Only development environments

## Migration from LazyNix to Pure Nix

When you need advanced Nix features, migration is seamless. LazyNix generates a standard `flake.nix`, so:

1. ⚙️ Run `lnix generate` to produce the latest `flake.nix` from `lazynix.yaml`
2. 🗑️ Delete `lazynix.yaml`
3. ✏️ Continue editing `flake.nix` directly

That's all! Your development environment keeps working without any changes.

## Contribution

We welcome contributions!

## License

This project is licensed under the [MIT License](./LICENSE).

