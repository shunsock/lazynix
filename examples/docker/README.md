# Docker Isolation Example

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

## Escape Hatch (Pure Nix + Docker)

The generated `flake.nix` exposes `packages.docker` directly, so you can build and load the image without `lnix`:

```bash
nix build .#docker
docker load < result
docker run --rm --init -it --platform linux/amd64 --mount "type=bind,source=$PWD,target=/workspace" -w /workspace lazynix-docker-devshell:latest
```
