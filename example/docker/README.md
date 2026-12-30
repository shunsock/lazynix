# Docker Isolation Example

[日本語](./README.jp.md)

Run the exact same Nix-defined DevShell inside an isolated Linux Docker container built via `dockerTools.buildLayeredImage`, or switch back to native `nix develop` on demand.

## Pre-Requirements

- [Nix](https://nixos.org/download/)
- Docker (Docker Desktop, OrbStack, Colima, or `dockerd`) when running on the `docker` runtime (the default here, or `--docker`)
  - On macOS (Darwin), images build natively without a Nix Linux builder whenever the declared Linux packages hit the Nix binary cache. A Linux builder (e.g., OrbStack, Determinate Nix, or `nix.linux-builder`) is only needed when building uncached Linux packages from source.

## Configuration

```yaml
devShell:
  allowUnfree: true
  runtime:
    default: docker
    nix: {}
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
# Enter isolated Docker container (the `default: docker` runtime)
lnix develop

# Run a single command inside the isolated Docker container
lnix run -- python --version

# Temporarily run on the host via native `nix develop`
lnix develop --nix

# Explicitly choose Docker (also works when `default` is `nix`)
lnix develop --docker
```

## Running a Coding Agent

Use `hiddenPaths` to conceal secrets that live inside the workspace, and `readonly: true` to protect files from the agent.
See the [coding agent example](../coding_agent/README.md).

## Notes

- `runtime` lists the runtimes you allow. This example declares both `nix` and `docker`, so `default` is required. It picks the runtime when you pass no flag.
- `--nix` and `--docker` choose among the declared runtimes. A runtime you did not declare is an error. To allow only Docker, remove `nix: {}` and `default`.
- Both `type: volume` and `type: bind` accept `readonly: true`. The default is `false`.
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
