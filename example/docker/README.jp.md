# Docker による隔離の example

[English](./README.md)

Nix で定義した開発シェルを、隔離された Linux の Docker コンテナで動かす例です。
イメージは `dockerTools.buildLayeredImage` でビルドします。
フラグを付けると、通常の `nix develop` に切り替えられます。

## 必要なもの

- [Nix](https://nixos.org/download/)
- Docker (Docker Desktop、OrbStack、Colima、`dockerd` のいずれか)。`runtime: docker` か `--docker` を使う場合に必要です。

macOS では、Linux 用パッケージが Nix のバイナリキャッシュにあれば、Linux builder なしでビルドできます。
キャッシュに無いパッケージをソースからビルドする場合だけ、Linux builder が必要です。
OrbStack、Determinate Nix、`nix.linux-builder` などを利用できます。

## 設定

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

## Docker と Nix を切り替える

```bash
# Docker コンテナに入る (runtime: docker の場合の既定)
lnix develop

# Docker コンテナの中でコマンドを 1 つ実行する
lnix run -- python --version

# 一時的に、ホスト上の `nix develop` で動かす
lnix develop --nix

# `runtime: nix` (既定) のプロジェクトで、一時的に Docker を使う
lnix develop --docker
```

## コーディングエージェントを動かす

ワークスペースの中にある秘密情報は `hiddenPaths` で隠せます。書き換えられたくないファイルは `readonly: true` で守れます。
詳しくは[コーディングエージェントの example](../coding_agent/README.jp.md)を参照してください。

## 補足

- コマンドラインのフラグは、`lazynix.yaml` の `runtime` より優先されます。
- `readonly: true` は、`type: volume` と `type: bind` のどちらにも指定できます。既定値は `false` です。
- `arch` は省略できます。指定できる値は `x86_64` (`amd64`) と `aarch64` (`arm64`) です。
- ネットワークを完全に遮断するには、`network: none` を指定します。
- `network` が `none` か `host` の場合、Docker は `ports` を無視します。両方を指定すると、LazyNix が警告を表示します。
- イメージの中では、Nix の `setupHook` は動きません。`PKG_CONFIG_PATH` や `PYTHONPATH` が必要なら、`env.envvar` か `shellHook` で設定してください。

## LazyNix を使わずに動かす

生成された `flake.nix` は `packages.docker` を公開しています。`lnix` が無くても、イメージをビルドして読み込めます。

```bash
nix build .#docker
docker load < result
docker run --rm --init -it --platform linux/amd64 --mount "type=bind,source=$PWD,target=/workspace" -w /workspace lazynix-docker-devshell:latest
```
