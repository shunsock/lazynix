# direnv の example

[English](./README.md)

`cd` でプロジェクトに入ると、開発環境を自動で読み込む例です。
direnv は、今使っているシェルに環境を読み込みます。
`lnix develop` が起動する `bash` ではなく、`zsh` や `fish` を使い続けられます。

## 必要なもの

- [Nix](https://nixos.org/download/) (experimental features の `nix-command` と `flakes` を有効にしたもの)
- [direnv](https://direnv.net/) ([シェルへの hook](https://direnv.net/docs/hook.html) を設定したもの)

`lnix` コマンドのインストールは、[インストール方法](../../README.jp.md#インストール方法)を参照してください。

## 設定

```yaml
devShell:
  runtime:
    nix: {}
  allowUnfree: true
  package:
    stable:
      - name: python312
      - name: uv
    unstable: []
    pinned: []
  env:
    envvar:
      - name: PYTHONPATH
        value: ./src
```

生成される `flake.nix` は通常の Nix flake です。[`.envrc`](./.envrc) に書くのは 1 行だけです。

```bash
use flake
```

## 使い方

次のコマンドは、**このディレクトリ** (`example/direnv`) で実行してください。

```bash
# .envrc の読み込みを許可する (初回のみ)
direnv allow

# 今のシェルでツールを使える
python --version
```

`lazynix.yaml` を編集したら、`flake.nix` を再生成してください。direnv に変更が反映されます。

```bash
lnix generate
```

## direnv なしで zsh や fish を使う

`lnix develop` は、`nix develop` の仕様により必ず `bash` を起動します。
別のシェルを使うには、`lnix run` から起動します。変数と `shellHook` は同じように適用されます。

```bash
lnix run -- zsh
lnix run -- fish
```

`flake.nix` が最新なら、`--` の前に `--no-regen` を付けると再生成を省けます。

## 補足

- `.direnv/` は `.gitignore` に追加してください。
- direnv が引き継ぐのは環境変数です。bash のエイリアス定義は引き継ぎません。
- `shellAlias` で定義したエイリアスは、LazyNix が `$PATH` に加えるラッパーを通じて動きます。
