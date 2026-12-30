# 環境変数の example

[English](./README.md)

環境変数を dotenv ファイルから読み込むか、`lazynix.yaml` に直接書く例です。

## 必要なもの

必要なのは [Nix](https://nixos.org/) だけです。[nixos.org/download](https://nixos.org/download/) からインストールしてください。

`lnix` コマンドのインストールは、[インストール方法](../../README.jp.md#インストール方法)を参照してください。

## 設定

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

`devShell.package` は省略できます。この例は変数を設定するだけなので省いています。

## 使い方

次のコマンドは、**このディレクトリ** (`example/env`) で実行してください。

```bash
lnix run -- printenv APP_ENV DATABASE_URL
```

## `dotenv`

- パスだけを書いたファイルは必須です。ファイルが無いと検証に失敗します。
- 存在しない可能性があるファイルには `{path, optional: true}` を使います。Git 管理外の個人設定などが該当します。

## `envvar`

- `dotenv` のファイルを先に読み込みます。同じ名前の変数は `envvar` の値になります。
- 各項目は `export NAME="value"` として出力されます。
- `\`、`"`、`` ` `` は自動でエスケープします。スペースやシェルの特殊文字を含む値も、そのまま渡せます。
- `$` はエスケープしません。`$PWD/bin:$PATH` のような展開を利用できます。
