# Environment Variables Example

[日本語](./README.jp.md)

Load environment variables from dotenv files, or define them directly in `lazynix.yaml`.

## Pre-Requirements

[Nix](https://nixos.org/) is all you need. Install from [nixos.org/download](https://nixos.org/download/).

For installing the `lnix` command permanently, see [Installation](../../README.md#installation).

## Configuration

```yaml
devShell:
  runtime:
    nix: {}
  allowUnfree: true
  env:
    dotenv:
      - ./development.env
      - path: ./local.env
        optional: true
    envvar:
      - name: PYTHONPATH
        value: ./src
      - name: DATABASE_URL
        value: "postgres://user:pass@localhost/app?sslmode=disable&connect_timeout=5"
      - name: PATH
        value: $PWD/bin:$PATH
  shellHook:
    - "echo APP_ENV is $APP_ENV"
```

`devShell.package` is optional. This example omits it because it only sets variables.

## Usage

Run the commands below from **this directory** (`example/env`):

```bash
lnix run -- printenv APP_ENV DATABASE_URL
```

## `dotenv`

- A plain entry is required: validation fails when the file is missing.
- Use `{path, optional: true}` for a file that may not exist, such as a gitignored
  file holding personal settings.

## `envvar`

- `dotenv` files are loaded first, so an `envvar` entry with the same name wins.
- Each entry is emitted as `export NAME="value"`. `\`, `"`, and `` ` `` are escaped
  automatically, so values with spaces or shell metacharacters are passed through intact.
- `$` is left alone, so expansion such as `$PWD/bin:$PATH` works.
