# Coding Agent Example

[日本語](./README.jp.md)

Run a coding agent inside a Docker container.
The agent sees only the workspace and the host paths and variables you list, and you can hide secrets from it.

| Directory | Agent |
| --------- | ----- |
| [claude_code](./claude_code/lazynix.yaml) | [Claude Code](https://code.claude.com/docs/en/overview) |
| [codex](./codex/lazynix.yaml) | [Codex CLI](https://github.com/openai/codex) |

## Pre-Requirements

- [Nix](https://nixos.org/download/)
- Docker (Docker Desktop, OrbStack, Colima, or `dockerd`)
- Claude Code: a Claude subscription or an Anthropic API key. On macOS, also a Nix Linux builder, because `claude-code` is unfree and not in the official Nix binary cache.
- Codex CLI: an OpenAI API key

For installing the `lnix` command permanently, see [Installation](../../README.md#installation).

## Configuration

This is the configuration for Claude Code. The [one for Codex CLI](./codex/lazynix.yaml) isolates the agent in the same way. Only the package, the login, and the environment variables differ.

```yaml
devShell:
  allowUnfree: true
  runtime:
    docker:
      user: host
      passEnv:
        - ANTHROPIC_API_KEY
        - CLAUDE_CODE_OAUTH_TOKEN
      hiddenPaths:
        - secret.env
      volumes:
        - type: volume
          source: lazynix-example-claude-home
          target: /home/lazynix/.claude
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
      - name: claude-code
    pinned: []
  env:
    envvar:
      - name: CLAUDE_CONFIG_DIR
        value: /home/lazynix/.claude
  task:
    login:
      description: "Sign in and keep the login in the Claude Code volume"
      commands:
        - "claude auth login"
    agent:
      description: "Give one instruction to Claude Code"
      commands:
        - "claude --dangerously-skip-permissions -p {{.CLI_ARGS}}"
  test:
    - "claude --version"
    - "test ! -s secret.env"
    - "test ! -w lazynix.yaml"
```

| Setting | Purpose |
| ------- | ------- |
| `user: host` | Files the agent writes belong to you, not to root |
| `passEnv` | Pass only the listed host variables to the container |
| `hiddenPaths` | Hide secrets that live inside the workspace |
| `type: volume` | Keep the login after the container is removed |
| `readonly: true` | Stop the agent from rewriting its sandbox settings or planting Git hooks |
| `CLAUDE_CONFIG_DIR` | Keep all Claude Code settings inside the volume |

`secret.env` holds a dummy value, so you can see the hiding at work.
In your own project, list your real secrets, such as `.env`.

## Usage

Run the commands below from the root of a clone of this repository.

### Claude Code

```bash
cd example/coding_agent/claude_code

# Check the isolation: the secret is empty and lazynix.yaml is read-only
nix run github:shunsock/lazynix -- test

# Sign in with your Claude subscription (first time only)
nix run github:shunsock/lazynix -- task login

# Give one instruction
nix run github:shunsock/lazynix -- task agent "Write a hello world script in bash"

# Or enter the container and run `claude` interactively
nix run github:shunsock/lazynix -- develop
```

Instead of signing in, you can set `ANTHROPIC_API_KEY`, or `CLAUDE_CODE_OAUTH_TOKEN`
created by `claude setup-token`, on the host. `ANTHROPIC_API_KEY` takes precedence over
the subscription, so unset it if you want to use the subscription.

### Codex CLI

```bash
cd example/coding_agent/codex

# Check the isolation
nix run github:shunsock/lazynix -- test

# Save the API key in the Docker volume (first time only)
export OPENAI_API_KEY="..."
nix run github:shunsock/lazynix -- task login

# Give one instruction
nix run github:shunsock/lazynix -- task agent "Write a hello world script in bash"
```

The `agent` task turns off the approvals of the agent itself. The container is the
sandbox instead, so do not declare `nix` under `runtime`. This example declares only `docker`, so `--nix` fails with an error instead of running on your host.

## What Is Protected

- A hidden file reads as empty, and a hidden directory has no entries. Writes to a hidden file are discarded, and writes into a hidden directory fail. The files on the host are untouched.
- Entries in `hiddenPaths` are literal paths relative to `lazynix.yaml`. Globs such as `**/.env` are rejected. A missing entry only prints a warning.
- The read-only `.git` mounts are `optional` because the example directories have no `.git` of their own. They take effect when `lazynix.yaml` sits at the root of a repository.
- While these mounts are in effect, commands that edit `.git/config`, such as `git push -u`, fail inside the container.

## What Is Not Protected

- `hiddenPaths` applies to the Docker runtime only, not to the host. With `docker` as the only declared runtime, `lnix develop --nix` is an error. If you also declare `nix`, `--nix` runs on the host and hides nothing.
- The agent can read the API key you pass to it and the login saved in the volume. Open only repositories you trust, and use a key with a spending limit.
- With the default `network: bridge`, the agent can send anything it can read to the internet.
- Git history is still readable, so a secret that was ever committed is not protected. If a hidden file is tracked by Git, it shows up as changed or deleted inside the container.
- Other workspace files stay writable, so review changes before running them on the host.
- At the root of a Git worktree or a submodule, `.git` is a file, so the `.git` mounts make LazyNix stop with an error. Use a normal clone.

## Using Another Agent

Replace the package under `package.unstable` with that of your agent, then adjust `passEnv`, the volume target, and the tasks.

## References

- [Docker isolation example](../docker/README.md): the other Docker settings
