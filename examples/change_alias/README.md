# Shell Alias Example

Load alias definitions from a file with `shellAlias`, so everyone on the project
shares the same shortcuts.

## Pre-Requirements

[Nix](https://nixos.org/) is all you need. Install from [nixos.org/download](https://nixos.org/download/).

For installing the `lnix` command permanently, see [Installation](../../README.md#installation).

## Configuration

[`lazynix.yaml`](./lazynix.yaml) points at [`aliases.sh`](./aliases.sh):

```yaml
devShell:
  allowUnfree: true
  package:
    stable:
      - name: git
      - name: eza
    unstable: []
    pinned: []
  shellAlias:
    - ./aliases.sh
  shellHook:
    - "echo 'Try: ll / gs'"
```

```bash
alias ll='eza --long --all'
alias gs='git status --short --branch'
```

Only `alias NAME=...` lines are loaded. Functions and other code in the file are ignored.

## Usage

Run the commands below from **this directory** (`examples/change_alias`),
because relative paths are resolved against `$PWD`:

```bash
# Use the aliases interactively
lnix develop

# Aliases also work without an interactive shell
lnix run -- gs
```

## Notes

- Each alias is also written as an executable wrapper under `.lazynix/aliases/bin`,
  which is prepended to `$PATH`. Add `.lazynix/` to your `.gitignore`.
- Wrappers run in a separate process, so an alias for a builtin such as `cd` or
  `export` only affects your shell in interactive bash.
- A wrapper cannot call another alias. Write the full command instead.
