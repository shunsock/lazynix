# Shell Alias Example

[日本語](./README.jp.md)

Load alias definitions from a file with `shellAlias`, so everyone on the project
shares the same shortcuts.

## Pre-Requirements

[Nix](https://nixos.org/) is all you need. Install from [nixos.org/download](https://nixos.org/download/).

For installing the `lnix` command permanently, see [Installation](../../README.md#installation).

## Configuration

[`lazynix.yaml`](./lazynix.yaml) points at [`aliases.sh`](./aliases.sh):

```yaml
devShell:
  runtime:
    nix: {}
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

Run the commands below from **this directory** (`example/change_alias`),
because relative paths are resolved against `$PWD`:

```bash
# Use the aliases interactively
lnix develop

# Aliases also work without an interactive shell
lnix run -- gs
```

## Notes

- Each alias is also written as an executable wrapper under `.lazynix/aliases/bin`,
  which is prepended to `$PATH`. This is how aliases work in `lnix run`, `lnix task`,
  `lnix test`, zsh, and fish. Add `.lazynix/` to your `.gitignore`.
- Variables such as `$USER` in an alias are expanded when the alias runs.
- An alias that shadows its own command, such as `alias ls='ls --color=auto'`, does not recurse.
- If `.lazynix/aliases/bin` is not writable, LazyNix silently skips the wrappers.

## Limitations of the Wrappers

Interactive bash loads the aliases natively, so only the third item applies there.

1. A wrapper cannot call another alias. Write the full command instead.
2. Wrappers run in a separate process, so an alias for a builtin such as `cd` or
   `export` does not change the calling shell.
3. An alias with an unbalanced quote fails with `unexpected EOF`.
4. Wrappers are created only for names matching `[A-Za-z_][A-Za-z0-9_+-]*`.
5. If you alias `bash`, `lnix test` cannot see your other aliases. The same goes for
   `sh` and `lnix task`.
