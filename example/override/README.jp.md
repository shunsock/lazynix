# channel の差し替えの example

[English](./README.md)

パッケージの取得元となる nixpkgs の channel を差し替える例です。
古いリリース、自分の fork、特定の commit を使いたいときに役立ちます。

## 必要なもの

必要なのは [Nix](https://nixos.org/) だけです。[nixos.org/download](https://nixos.org/download/) からインストールしてください。

`lnix` コマンドのインストールは、[インストール方法](../../README.jp.md#インストール方法)を参照してください。

## 設定

[`lazynix-settings.yaml`](./lazynix-settings.yaml) を `lazynix.yaml` と同じディレクトリに置きます。

```yaml
override-stable-package: "github:NixOS/nixpkgs/nixos-25.11"
```

| キー | 対象 | 既定値 |
| ---- | ---- | ------ |
| `override-stable-package` | `package.stable` | `github:NixOS/nixpkgs/nixos-26.05` |
| `override-unstable-package` | `package.unstable` | `github:NixOS/nixpkgs/nixos-unstable` |

どちらのキーも省略でき、片方だけの指定もできます。
値の形式は `github:OWNER/REPO/BRANCH` か `github:OWNER/REPO/COMMIT_HASH` です。

`lazynix.yaml` の変更は不要です。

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

## 使い方

次のコマンドは、**このディレクトリ** (`example/override`) で実行してください。

```bash
# flake.nix を再生成する (nixpkgs.url が nixos-25.11 を指す)
lnix generate

# 開発シェルに入る
lnix develop
```

## 補足

- チーム全員で同じ channel を使う場合は、`lazynix-settings.yaml` をコミットしてください。
- 1 つのパッケージだけを固定するなら、[バージョンの固定](../pinned/README.jp.md)を使ってください。
