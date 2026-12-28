# Docker Isolation Example

[日本語](./README.jp.md)

Run the exact same Nix-defined DevShell inside an isolated Linux Docker container built via `dockerTools.buildLayeredImage`, or switch back to native `nix develop` on demand.

## Pre-Requirements

- [Nix](https://nixos.org/download/)
- Docker (Docker Desktop, OrbStack, Colima, or `dockerd`) when using `runtime: docker` or `--docker`
  - On macOS (Darwin), images build natively without a Nix Linux builder whenever the declared Linux packages hit the Nix binary cache. A Linux builder (e.g., OrbStack, Determinate Nix, or `nix.linux-builder`) is only needed when building uncached Linux packages from source.

## Configuration

```yaml
devShell:
  allowUnfree: true
  runtime: docker
  docker:
    os: linux
    arch: x86_64
    workdir: /workspace
    network: bridge
    readonly: false
    user: host
    ports:
      - "127.0.0.1:8080:8080"
    passEnv:
      - GITHUB_TOKEN
    volumes:
      - type: volume
        source: lazynix-example-uv-cache
        target: /home/lazynix/.cache/uv
      - type: bind
        source: ~/.gitconfig
        target: /home/lazynix/.gitconfig
        readonly: true
        optional: true
  package:
    stable:
      - name: python312
      - name: uv
    unstable: []
    pinned: []
  shellHook:
    - "echo Isolated DevShell ready on $(uname -s)/$(uname -m)"
```

## Switching Between Docker and Nix Native

```bash
# Enter isolated Docker container (default when runtime: docker)
lnix develop

# Run a single command inside the isolated Docker container
lnix run -- python --version

# Temporarily run on the host via native `nix develop`
lnix develop --nix

# In projects with `runtime: nix` (the default), opt into Docker per command
lnix develop --docker
```

## Running a Coding Agent

The container sees only the workspace and the host paths and variables you list.
Use `hiddenPaths` to conceal secrets that live inside the workspace.

```yaml
devShell:
  runtime: docker
  docker:
    user: host
    passEnv:
      - OPENAI_API_KEY
    hiddenPaths:
      - .env
      - config/secrets
    volumes:
      - type: bind
        source: ./lazynix.yaml
        target: /workspace/lazynix.yaml
        readonly: true
      - type: bind
        source: ./.git/hooks
        target: /workspace/.git/hooks
        readonly: true
      - type: bind
        source: ./.git/config
        target: /workspace/.git/config
        readonly: true
  package:
    stable:
      - name: git
    unstable:
      - name: codex
    pinned: []
```

- A hidden file reads as empty, and a hidden directory has no entries. Writes to a hidden file are discarded, and writes into a hidden directory fail. The files on the host are untouched.
- Entries are literal paths relative to `lazynix.yaml`. Globs such as `**/.env` are rejected. A missing entry only prints a warning.
- `hiddenPaths` applies to the Docker runtime only, not to `lnix develop --nix`.
- Git history is still readable, so a secret that was ever committed is not protected. If a hidden file is tracked by Git, it shows up as changed or deleted inside the container.
- Both `type: volume` and `type: bind` accept `readonly: true`. The default is `false`.
- The read-only mounts above stop the agent from rewriting its own sandbox settings and from planting Git hooks that later run on the host. Commands that edit `.git/config`, such as `git push -u`, fail inside the container. Other workspace files stay writable, so review changes before running them on the host.
- With `network: bridge`, the agent can send anything it can read to the internet.
- `claude-code` is unfree and is not in the official Nix binary cache, so building it on macOS requires a Linux builder.

## Notes

- CLI flags take precedence over `runtime` in `lazynix.yaml`.
- `arch` is optional and accepts `x86_64` (`amd64`) or `aarch64` (`arm64`).
- Set `network: none` for full network isolation. Docker discards `ports` with `none`
  and `host`, so LazyNix prints a warning when you combine them.
- Nix `setupHook`s do not run in the image. Variables they would set, such as
  `PKG_CONFIG_PATH` or `PYTHONPATH`, must be exported via `env.envvar` or `shellHook`.

## Escape Hatch (Pure Nix + Docker)

The generated `flake.nix` exposes `packages.docker` directly, so you can build and load the image without `lnix`:

```bash
nix build .#docker
docker load < result
docker run --rm --init -it --platform linux/amd64 --mount "type=bind,source=$PWD,target=/workspace" -w /workspace lazynix-docker-devshell:latest
```
