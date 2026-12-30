# CI Example

[日本語](./README.jp.md)

Use the same development shell in GitHub Actions as on your machine, and fail a
pull request when `flake.nix` is stale or the shell no longer builds.

## Pre-Requirements

[Nix](https://nixos.org/) is all you need. Install from [nixos.org/download](https://nixos.org/download/).

For installing the `lnix` command permanently, see [Installation](../../README.md#installation).

## Configuration

```yaml
devShell:
  runtime:
    nix: {}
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

Run the same checks locally from **this directory** (`example/ci`):

```bash
lnix generate --check
lnix test
```

When `flake.nix` is stale, `lnix generate --check` shows the first difference:

```text
✗ flake.nix is out of date with lazynix.yaml
  run `lnix generate` to regenerate it

  line 12:
    expected: buildInputs = [ pkgs.bash pkgs.vim ];
    actual:   buildInputs = [ pkgs.bash ];
```

## Validating Packages with `lnix lint`

`lnix lint` evaluates every package in `stable`, `unstable`, and `pinned`, and exits
with `1` if any of them fails. Add it to the workflow to catch a typo in a package
name without building the shell.

- It follows `devShell.allowUnfree`. With `allowUnfree: false`, an unfree package is
  reported as `UNFREE_LICENSE_DENIED`.
- It resolves every `pinned` version again instead of using `flake.nix` as a cache,
  so it needs network access.

## Notes

- `lnix generate` runs offline unless it has to resolve a new `pinned` version.
- Commit `lazynix.yaml`, `flake.nix`, and `flake.lock`. Without `flake.lock`, CI
  resolves the latest nixpkgs commit and may use different versions from yours.
