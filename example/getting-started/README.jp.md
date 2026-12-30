# はじめの一歩の example

[English](./README.md)

## 必要なもの

必要なのは [Nix](https://nixos.org/) だけです。[nixos.org/download](https://nixos.org/download/) からインストールしてください。

## 開発シェルを起動する

LazyNix をインストールしなくても、次のコマンドで起動できます。

```shell
nix run github:shunsock/lazynix -- develop # lnix をインストールしていない場合
lnix develop # lnix をインストールした場合
```

## 好きな CLI を使う

Nix に登録されている CLI なら、どれでも使えます。
パッケージは [search.nixos.org](https://search.nixos.org/packages) で検索できます。

```shell
vim lazynix.yaml # lazynix.yaml を編集する
```

```yaml
devShell:
  runtime:
    nix: {}
  allowUnfree: true
  package:
    stable:
      - name: python312
      - name: uv
      # ここに好きな CLI を追加する
    unstable: []
    pinned: []
  shellHook:
    - "echo $(python --version) ready!"
    - "echo $(uv --version) ready!"
```

```shell
nix run github:shunsock/lazynix -- run cli_you_added # lnix をインストールしていない場合
lnix run cli_you_added # lnix をインストールした場合
```

### ヒント

エイリアスを設定すると、インストールせずに `lnix` として呼び出せます。

```shell
alias lnix='nix run github:shunsock/lazynix --'
```

## `lnix` コマンドを直接使う

インストールの手順は、リポジトリの README の[インストール方法](../../README.jp.md#インストール方法)を参照してください。
