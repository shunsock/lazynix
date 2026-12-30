# シェルのエイリアスの example

[English](./README.md)

`shellAlias` でエイリアスの定義ファイルを読み込む例です。プロジェクトの全員が同じエイリアスを使えます。

## 必要なもの

必要なのは [Nix](https://nixos.org/) だけです。[nixos.org/download](https://nixos.org/download/) からインストールしてください。

`lnix` コマンドのインストールは、[インストール方法](../../README.jp.md#インストール方法)を参照してください。

## 設定

[`lazynix.yaml`](./lazynix.yaml) で [`aliases.sh`](./aliases.sh) を指定します。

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

読み込むのは `alias NAME=...` の行だけです。関数を含め、それ以外のコードは無視します。

## 使い方

次のコマンドは、**このディレクトリ** (`example/change_alias`) で実行してください。
相対パスは `$PWD` を基準に解決されます。

```bash
# 対話シェルでエイリアスを使う
lnix develop

# 対話シェルに入らずに使う
lnix run -- gs
```

## 補足

- 各エイリアスは、`.lazynix/aliases/bin` に実行可能なラッパーとしても書き出されます。
- ラッパーのディレクトリは `$PATH` の先頭に加わります。この仕組みにより、`lnix run`、`lnix task`、`lnix test` でもエイリアスが動きます。zsh と fish でも使えます。
- `.lazynix/` は `.gitignore` に追加してください。
- `$USER` などの変数は、エイリアスの実行時に展開されます。
- `alias ls='ls --color=auto'` のように元のコマンドと同名でも、再帰しません。
- `.lazynix/aliases/bin` に書き込めない場合、ラッパーは何も表示せずに省かれます。

## ラッパーの制限

対話シェルの bash はエイリアスを直接読み込みます。次のうち bash にも当てはまる制限は、3 番目の項目だけです。

1. ラッパーから別のエイリアスは呼べません。代わりに元のコマンドを書いてください。
2. ラッパーは別プロセスで動きます。`cd` や `export` のエイリアスは、呼び出し元のシェルに影響しません。
3. 引用符が閉じていないエイリアスは、`unexpected EOF` で失敗します。
4. ラッパーを作るのは、名前が `[A-Za-z_][A-Za-z0-9_+-]*` に一致するエイリアスだけです。
5. `bash` をエイリアスにすると、`lnix test` からほかのエイリアスが見えなくなります。`sh` をエイリアスにすると、`lnix task` からほかのエイリアスが見えなくなります。
