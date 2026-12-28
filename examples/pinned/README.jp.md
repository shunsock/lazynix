# バージョン固定の example

[English](./README.md)

**stable** のパッケージと、バージョンを固定した **pinned** のパッケージを組み合わせる例です。
ここでは、現在の stable channel に無い Go `1.21.13` を使います。

## 必要なもの

必要なのは [Nix](https://nixos.org/) だけです。[nixos.org/download](https://nixos.org/download/) からインストールしてください。

`lnix` コマンドのインストールは、[インストール方法](../../README.jp.md#インストール方法)を参照してください。

## 設定

```yaml
devShell:
  allowUnfree: true
  package:
    stable:
      - name: python312
      - name: uv
    unstable: []
    pinned:
      - name: go
        version: "1.21.13"
  shellHook:
    - "echo Python $(python --version) ready!"
    - "echo Go $(go version) ready!"
```

## 使い方

次のコマンドは、**このディレクトリ** (`examples/pinned`) で実行してください。

```bash
# go 1.21.x を提供する nixpkgs の commit を調べる
nix run github:shunsock/lazynix -- search go -v '>=1.21,<1.22'

# 開発シェルに入る (初回に go 1.21.13 を解決して固定する)
nix run github:shunsock/lazynix -- develop
```

## 緩いバージョン指定

`version` には `"3.11.x"` のような緩い指定も書けます。
LazyNix は、緩い指定を `3.11.9` のような具体的なバージョンに解決します。
`flake.nix` に埋め込むのは、解決後のバージョンです。

## 同じパッケージは 1 回だけ宣言する

同じパッケージを複数回宣言すると、LazyNix はエラーにします。
別々のセクションに書いた場合も、`pinned` に 2 回書いた場合も同じです。
重複を許すと、`PATH` で優先されるバージョンが `buildInputs` の順序で決まります。
その結果、固定したバージョンが気付かないうちに無視されるおそれがあります。

```text
Package 'go' is declared more than once (stable, pinned@1.21.13); keep exactly one declaration so the intended version is the one on PATH
```

## 解決結果のキャッシュ

`flake.nix` が無い状態で `lnix develop` を実行すると、LazyNix は次の順でバージョンを解決します。

1. [`nix-versions`](https://lazamar.github.io/download-specific-package-version-with-nix/) で、指定したバージョンを提供する nixpkgs の commit を調べます。
2. 得られた 7 桁の短縮 SHA を、Devbox v1 resolve API で 40 桁の SHA に展開します。
3. 40 桁の SHA を、`flake.nix` の input の URL に埋め込みます。

2 回目以降は、`flake.nix` の `url` と `buildInputs` の行を名前で照合します。
一致すれば解決を省くため、上流の索引が変わっても固定したバージョンを再現できます。
`lazynix.yaml` は書き換えません。

## 参考

- リポジトリの README: [インストール方法](../../README.jp.md#インストール方法)
- 設計文書: [document/jp/design/version_pinning.md](../../document/jp/design/version_pinning.md)
