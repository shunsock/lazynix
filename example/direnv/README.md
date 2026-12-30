# direnv Example

[日本語](./README.jp.md)

Load the development environment automatically when you `cd` into the project.
Because direnv loads it into your current shell, you can keep using `zsh` or `fish`
instead of the `bash` that `lnix develop` starts.

## Pre-Requirements

- [Nix](https://nixos.org/download/) with the `nix-command` and `flakes` experimental features enabled
- [direnv](https://direnv.net/), [hooked into your shell](https://direnv.net/docs/hook.html)

For installing the `lnix` command permanently, see [Installation](../../README.md#installation).

## Configuration

```yaml
devShell:
  runtime:
    nix: {}
  allowUnfree: true
  package:
    stable:
      - name: python312
      - name: uv
    unstable: []
    pinned: []
  env:
    envvar:
      - name: PYTHONPATH
        value: ./src
```

The generated `flake.nix` is a regular Nix flake, so [`.envrc`](./.envrc) needs only one line:

```bash
use flake
```

## Usage

Run the commands below from **this directory** (`example/direnv`):

```bash
# Allow direnv to load .envrc (first time only)
direnv allow

# The tools are now available in your own shell
python --version
```

After editing `lazynix.yaml`, regenerate `flake.nix` so that direnv picks up the change:

```bash
lnix generate
```

## Using zsh or fish Without direnv

`lnix develop` always starts `bash`, because `nix develop` does. To work in another
shell, start it through `lnix run`. The same variables and `shellHook` apply:

```bash
lnix run -- zsh
lnix run -- fish
```

Add `--no-regen` before `--` to skip regenerating `flake.nix` when it is already up to date.

## Notes

- Add `.direnv/` to your `.gitignore`.
- direnv carries over environment variables, not bash alias definitions. Aliases
  declared with `shellAlias` still work through the wrappers LazyNix adds to `$PATH`.
