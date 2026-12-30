# Channel Override Example

[日本語](./README.jp.md)

Replace the nixpkgs channels that LazyNix takes packages from. This is useful when
you need an older release, your own fork, or a specific nixpkgs commit.

## Pre-Requirements

[Nix](https://nixos.org/) is all you need. Install from [nixos.org/download](https://nixos.org/download/).

For installing the `lnix` command permanently, see [Installation](../../README.md#installation).

## Configuration

Put [`lazynix-settings.yaml`](./lazynix-settings.yaml) next to `lazynix.yaml`:

```yaml
override-stable-package: "github:NixOS/nixpkgs/nixos-25.11"
```

| Key | Applies to | Default |
| --- | ---------- | ------- |
| `override-stable-package` | `package.stable` | `github:NixOS/nixpkgs/nixos-26.05` |
| `override-unstable-package` | `package.unstable` | `github:NixOS/nixpkgs/nixos-unstable` |

Both keys are optional and independent. The value has the form
`github:OWNER/REPO/BRANCH` or `github:OWNER/REPO/COMMIT_HASH`.

`lazynix.yaml` itself needs no change:

```yaml
devShell:
  runtime:
    nix: {}
  allowUnfree: true
  package:
    stable:
      - name: jq
    unstable: []
    pinned: []
  shellHook:
    - "echo $(jq --version) ready!"
```

## Usage

Run the commands below from **this directory** (`example/override`):

```bash
# Regenerate flake.nix; nixpkgs.url now points at nixos-25.11
lnix generate

# Enter the dev shell
lnix develop
```

## Notes

- Commit `lazynix-settings.yaml` when the whole team should use the same channel.
- To fix the version of a single package, use [version pinning](../pinned/README.md) instead.
