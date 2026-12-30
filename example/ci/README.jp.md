# CI の example

[English](./README.md)

手元と同じ開発シェルを GitHub Actions で使う例です。
`flake.nix` が古い場合や、開発シェルをビルドできない場合に、CI が失敗します。

## 必要なもの

必要なのは [Nix](https://nixos.org/) だけです。[nixos.org/download](https://nixos.org/download/) からインストールしてください。

`lnix` コマンドのインストールは、[インストール方法](../../README.jp.md#インストール方法)を参照してください。

## 設定

```yaml
devShell:
  runtime:
    nix: {}
  allowUnfree: true
  package:
    stable:
      - name: shellcheck
      - name: shfmt
    unstable: []
    pinned: []
  test:
    - "shellcheck hello.sh"
    - "shfmt -d hello.sh"
```

[`.github/workflows/check_devshell.yaml`](./.github/workflows/check_devshell.yaml) は、次の 2 つのコマンドを実行します。

| コマンド | 失敗する条件 |
| -------- | ------------ |
| `lnix generate --check` | `flake.nix` が無いか、`lazynix.yaml` と一致しない。ファイルは書き換えない |
| `lnix test` | 開発シェルをビルドできないか、`test:` のコマンドが失敗する |

GitHub が実行するのは、リポジトリ直下の `.github/workflows` にあるワークフローだけです。
自分のプロジェクトで使うときは、そこへファイルをコピーしてください。

## 使い方

同じ検査を手元で実行できます。**このディレクトリ** (`example/ci`) で実行してください。

```bash
lnix generate --check
lnix test
```

`flake.nix` が古いと、`lnix generate --check` は最初の差分を表示します。

```text
✗ flake.nix is out of date with lazynix.yaml
  run `lnix generate` to regenerate it

  line 12:
    expected: buildInputs = [ pkgs.bash pkgs.vim ];
    actual:   buildInputs = [ pkgs.bash ];
```

## `lnix lint` でパッケージを検査する

`lnix lint` は、`stable`、`unstable`、`pinned` のすべてのパッケージを評価します。
失敗したパッケージがあると `1` を返します。
`lnix lint` をワークフローに加えると、パッケージ名の誤字を見つけられます。開発シェルのビルドは不要です。

- `lnix lint` は `devShell.allowUnfree` の設定に従います。`allowUnfree: false` の場合、unfree のパッケージを `UNFREE_LICENSE_DENIED` として報告します。
- `pinned` のバージョンは、`flake.nix` をキャッシュとして使わず毎回解決します。そのため、ネットワーク接続が必要です。

## 補足

- `lnix generate` は、新しい `pinned` のバージョンを解決するとき以外はオフラインで動きます。
- `lazynix.yaml`、`flake.nix`、`flake.lock` をコミットしてください。
- `flake.lock` が無いと、CI は最新の nixpkgs を使います。その場合、手元と違うバージョンになることがあります。
