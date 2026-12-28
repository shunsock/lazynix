<p align="center">
  <img width="512" height="256" alt="LazyNix Logo" src="./logo.png" />
</p>
<p align="center">
  <em>Providing reproducible environments for all developers</em>
</p>

[日本語版 README](./README.jp.md)

LazyNix gives you reproducible development shells, plus the tools to work with them.

- ❄️ **Reproducible**: LazyNix is powered by [Nix](https://nixos.org). Unlike with many other systems, adding a new dependency won't break your environment.
- 🚀 **Easy to start**: Nix is a wonderful tool, but functional languages are unfamiliar to many people. With LazyNix, all you write is YAML.
- 🗑 **Easy to throw away**: Everything LazyNix produces ends up in `flake.nix` and `flake.lock`. Once you want to customize things your own way, throw this tool away and switch to Nix!

## Installation

We **strongly recommend** installing with [Nix](https://nixos.org/).

### ❄️ Nix

If you don't have Nix yet, install it from the [official site (nixos.org)](https://nixos.org/download/).

```bash
# Install from GitHub
nix profile install github:shunsock/lazynix
```

### 📦 Manual Installation

You can also install a binary directly from [GitHub Releases](https://github.com/shunsock/lazynix/releases).
The supported platforms are x86_64-linux, aarch64-linux, and aarch64-darwin (macOS).

```shell
# Pick your platform: lnix-${ARCHITECTURE_NAME}-${OS_NAME}
curl -L -o lnix https://github.com/shunsock/lazynix/releases/latest/download/lnix-x86_64-linux
chmod +x lnix
sudo mv lnix /usr/local/bin/
```

To build from source, run:

```shell
git clone https://github.com/shunsock/lazynix.git && cd lazynix
nix build # the binary is result/bin/lnix
```

## Usage

### Initialize a Project

First, create a LazyNix project:

```shell
lnix init
```

This command generates two files:

- 📝 `lazynix.yaml` - your development shell configuration
- ⚙️ `flake.nix` - the compiled result of that configuration (do not edit it while you are using LazyNix)

Inside a Git repository, `git add` them:

```shell
git add lazynix.yaml flake.nix
```

### Edit lazynix.yaml

If you are new to LazyNix, start here:

- [First steps](examples/getting-started/lazynix.yaml): a Python development environment with the most standard configuration.

For real-world projects, these two are also worth a look:

- [Pin exact package versions](examples/pinned/lazynix.yaml): fix the versions of the packages in your development shell.
- [Use Docker as the runtime](examples/docker/lazynix.yaml): run your DevShell on Docker.

### Enter the Development Shell

Now it's time to start your development shell. Run:

```bash
lnix develop
```

LazyNix then does the following:

1. Reads `lazynix.yaml`
2. Generates the corresponding `flake.nix`
3. Updates `flake.lock` if the `--update` flag is given
4. Enters the development shell

Step 3 is easy to miss but important. The `--update` flag updates the dependency lock file. It is off by default, so pass it explicitly when you want to update. (Alternatively, `lnix update` does the same without entering the shell.)

Let's run `hello` without entering the development shell:

```bash
lnix run -- hello
```

## Explore More Features

The [examples README](examples/README.md) lists every example and the command reference.

To get the most out of LazyNix, see these examples too:

- [Run tasks and tests](examples/task-and-test/lazynix.yaml): LazyNix has a built-in task runner and test runner.
- [Set environment variables](examples/env/README.md): load dotenv files or define variables in YAML.
- [Change shell aliases](examples/change_alias/lazynix.yaml): useful when you want to customize how you work inside the shell.
- [Combine with direnv](examples/direnv/README.md): use LazyNix together with direnv.
- [Verify the build in CI](examples/ci/README.md): catch a stale `flake.nix` or a broken development shell in CI.
- [Override Nix channels](examples/override/README.md): replace the nixpkgs channel that packages come from.

## Outgrown LazyNix?

If you have been using LazyNix, you already have a generated `flake.nix` and `flake.lock`. They work as a regular Nix configuration as they are.

1. ⚙️ To be safe, run `lnix generate` to regenerate `flake.nix`.
2. 🗑️ Delete `lazynix.yaml`.

Congratulations, you are now a full-fledged Nix user!

## Contributing

Contributions are welcome, in any language!

## License

[MIT License](./LICENSE)
