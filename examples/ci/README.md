# CI Example

Use the same development shell in GitHub Actions as on your machine, and fail a
pull request when `flake.nix` is stale or the shell no longer builds.

## Pre-Requirements

[Nix](https://nixos.org/) is all you need. Install from [nixos.org/download](https://nixos.org/download/).

For installing the `lnix` command permanently, see [Installation](../../README.md#installation).

## Configuration

```yaml
devShell:
  allowUnfree: true
  package:
    stable:
      - name: shellcheck
      - name: shfmt
    unstable: []
    pinned: []
  test:
    - "shellcheck hello.sh"
    - "shfmt -d hello.sh"
```

[`.github/workflows/check_devshell.yaml`](./.github/workflows/check_devshell.yaml)
runs two commands:

| Command | Fails when |
| ------- | ---------- |
| `lnix generate --check` | `flake.nix` is missing or does not match `lazynix.yaml`. It never writes the file. |
| `lnix test` | The shell does not build, or any command under `test:` fails. |

GitHub only runs workflows in the `.github/workflows` directory at the root of a
repository, so copy the file there to use it in your project.

## Usage

Run the same checks locally from **this directory** (`examples/ci`):

```bash
lnix generate --check
lnix test
```

## Notes

- Commit `lazynix.yaml`, `flake.nix`, and `flake.lock`. Without `flake.lock`, CI
  resolves the latest nixpkgs commit and may use different versions from yours.
