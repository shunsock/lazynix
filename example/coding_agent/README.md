# Coding Agent Example

[日本語](./README.jp.md)

Run a coding agent ([Codex CLI](https://github.com/openai/codex)) inside a Docker container.
The agent sees only the workspace and the host paths and variables you list, and your secrets stay hidden.

## Pre-Requirements

- [Nix](https://nixos.org/download/)
- Docker (Docker Desktop, OrbStack, Colima, or `dockerd`)
- An OpenAI API key

For installing the `lnix` command permanently, see [Installation](../../README.md#installation).

## Configuration

```yaml
devShell:
  runtime: docker
  docker:
    user: host
    passEnv:
      - OPENAI_API_KEY
    hiddenPaths:
      - secret.env
    volumes:
      - type: volume
        source: lazynix-example-codex-home
        target: /home/lazynix/.codex
      - type: bind
        source: ./lazynix.yaml
        target: /workspace/lazynix.yaml
        readonly: true
      - type: bind
        source: ./.git/hooks
        target: /workspace/.git/hooks
        readonly: true
        optional: true
      - type: bind
        source: ./.git/config
        target: /workspace/.git/config
        readonly: true
        optional: true
  package:
    stable:
      - name: git
    unstable:
      - name: codex
    pinned: []
  task:
    login:
      description: "Save the API key in the Codex volume"
      commands:
        - "printenv OPENAI_API_KEY | codex login --with-api-key"
    agent:
      description: "Give one instruction to Codex"
      commands:
        - "codex exec --skip-git-repo-check --dangerously-bypass-approvals-and-sandbox {{.CLI_ARGS}}"
  test:
    - "codex --version"
    - "test ! -s secret.env"
    - "test ! -w lazynix.yaml"
```

| Setting | Purpose |
| ------- | ------- |
| `user: host` | Files the agent writes belong to you, not to root |
| `passEnv` | Pass only the listed host variables to the container |
| `hiddenPaths` | Hide secrets that live inside the workspace |
| `type: volume` | Keep the Codex login after the container is removed |
| `readonly: true` | Stop the agent from rewriting its sandbox settings or planting Git hooks |

`secret.env` holds a dummy value, so you can see the hiding at work.
In your own project, list your real secrets, such as `.env`.

## Usage

Run the commands below from **this directory** (`example/coding_agent`):

```bash
# Check the isolation: the secret is empty and lazynix.yaml is read-only
nix run github:shunsock/lazynix -- test

# Save the API key in the Docker volume (first time only)
export OPENAI_API_KEY="..."
nix run github:shunsock/lazynix -- task login

# Give one instruction
nix run github:shunsock/lazynix -- task agent "Write a hello world script in bash"

# Or enter the container and run `codex` interactively
nix run github:shunsock/lazynix -- develop
```

The `agent` task turns off Codex's own approvals and sandbox. The container is the
sandbox instead, so do not run this task with `--nix`, which runs it directly on your host.

## What Is Protected

- A hidden file reads as empty, and a hidden directory has no entries. Writes to a hidden file are discarded, and writes into a hidden directory fail. The files on the host are untouched.
- Entries in `hiddenPaths` are literal paths relative to `lazynix.yaml`. Globs such as `**/.env` are rejected. A missing entry only prints a warning.
- The read-only `.git` mounts are `optional` because this directory has no `.git` of its own. They take effect when `lazynix.yaml` sits at the root of a repository.
- Commands that edit `.git/config`, such as `git push -u`, fail inside the container.

## What Is Not Protected

- `hiddenPaths` applies to the Docker runtime only, not to `lnix develop --nix`.
- The agent can read the API key you pass to it. Use a key with a spending limit.
- With the default `network: bridge`, the agent can send anything it can read to the internet.
- Git history is still readable, so a secret that was ever committed is not protected. If a hidden file is tracked by Git, it shows up as changed or deleted inside the container.
- Other workspace files stay writable, so review changes before running them on the host.
- In a Git worktree or a submodule, `.git` is a file, so the `.git` mounts make LazyNix stop with an error. Use a normal clone.

## Using Another Agent

Replace `codex` with the package of your agent, then adjust `passEnv`, the volume target, and the tasks.

`claude-code` is unfree, so it also needs `allowUnfree: true`. It is not in the official
Nix binary cache, so building it on macOS requires a Linux builder.

## References

- [Docker isolation example](../docker/README.md): the other Docker settings
