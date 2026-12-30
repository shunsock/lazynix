# LazyNix Examples

[日本語](./README.jp.md)

Each directory is a small project you can run as is. Its README explains the feature in detail.

| Example | What it shows |
| ------- | ------------- |
| [getting-started](./getting-started/README.md) | The standard configuration, using Python |
| [env](./env/README.md) | Environment variables and dotenv files |
| [task-and-test](./task-and-test/README.md) | Named tasks and tests |
| [change_alias](./change_alias/README.md) | Shell aliases |
| [direnv](./direnv/README.md) | direnv, and using zsh or fish |
| [pinned](./pinned/README.md) | Exact package versions |
| [override](./override/README.md) | Different nixpkgs channels |
| [docker](./docker/README.md) | Docker as the runtime |
| [coding_agent](./coding_agent/README.md) | Claude Code and Codex CLI isolated in Docker |
| [ci](./ci/README.md) | Checks in GitHub Actions |

## Command Reference

If you have not installed `lnix`, replace it with `nix run github:shunsock/lazynix --`.
Run `lnix <command> --help` for the full description of a command.

| Command | Description | Flags |
| ------- | ----------- | ----- |
| `init` | Create `lazynix.yaml` and `flake.nix` from templates | `--force` (`-f`): overwrite existing files |
| `update` | Regenerate `flake.nix`, then update `flake.lock`, without entering the shell | |
| `generate` | Regenerate `flake.nix` without entering the shell | `--check`: compare instead of writing |
| `develop` | Regenerate `flake.nix` and enter the development shell | `--update`, `--docker`, `--nix` |
| `run [--] <command>...` | Run one command in the development shell | `--update`, `--no-regen`, `--docker`, `--nix` |
| `test` | Run the commands under `devShell.test` | `--update`, `--docker`, `--nix` |
| `task [name] [args...]` | Run a task from `devShell.task`, or list the tasks | `--list`, `--docker`, `--nix` |
| `lint` | Check that every declared package can be evaluated | `--verbose` (`-v`), `--arch <target>` |
| `search <package>` | Look up the available versions of a package | `--version <semver>` (`-v`), `--json` (`-j`), `--one` (`-1`) |

Flags shared by several commands:

- `--update`: update `flake.lock` first
- `--no-regen`: skip regenerating `flake.nix`
- `--docker` / `--nix`: choose the runtime from those declared under `devShell.runtime` (an undeclared runtime is an error)

### Config Directory

LazyNix looks for `lazynix.yaml` and `lazynix-settings.yaml` in the current directory.
Use `--config-dir` (`-C`) or `LAZYNIX_CONFIG_DIR` to change it:

```bash
lnix -C ./configs develop
LAZYNIX_CONFIG_DIR=./configs lnix develop
```

### Exit Codes

- `run`, `task`, and `test` propagate the exit code of the underlying process.
- `lint` exits with `1` when any package fails validation.
- `generate --check` exits with `1` when `flake.nix` is missing or stale.

### Generated Files and Git

Nix refuses to read a file that Git does not know about. Inside a Git repository,
LazyNix therefore runs `git add --intent-to-add` on `flake.nix` and `flake.lock`
after writing them. You still need to `git add` them before committing.
