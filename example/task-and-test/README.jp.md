# タスクとテストの example

[English](./README.md)

`lazynix.yaml` の `devShell` に書ける、2 種類のワークフローの例です。

- `task:` は名前付きのワークフローです。`description` と `{{.CLI_ARGS}}` を使えます。
- `test:` は、順番に実行するコマンドのリストです。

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
      - name: python312
      - name: uv
    unstable: []
    pinned: []

  shellHook:
    - "echo 'Try: lnix task fmt / lnix task review <expr> / lnix test'"

  task:
    fmt:
      description: "Format Python sources with ruff"
      commands:
        - "uv run ruff format ."
    review:
      description: "Run a subset of pytest via CLI_ARGS"
      commands:
        - "uv run pytest {{.CLI_ARGS}}"

  test:
    - "uv run ruff check ."
    - "uv run pytest -q"
```

## 使い方

次のコマンドは、**このディレクトリ** (`example/task-and-test`) で実行してください。

```bash
# 開発シェルに入る
nix run github:shunsock/lazynix -- develop

# タスクを実行する (引数なし)
nix run github:shunsock/lazynix -- task fmt        # `uv run ruff format .` を実行する

# CLI_ARGS に引数を渡してタスクを実行する
nix run github:shunsock/lazynix -- task review tests/test_api.py::test_auth
# 展開結果: uv run pytest 'tests/test_api.py::test_auth'

# すべてのテストを実行する (`test:` の 2 項目を順番に実行する)
nix run github:shunsock/lazynix -- test
```

### タスクの一覧表示

`lnix task` を名前なしで実行するか、`--list` を付けると、タスクの一覧を表示します。

```text
Available tasks:
  fmt     Format Python sources with ruff
  review  Run a subset of pytest via CLI_ARGS
```

タスク名を間違えると、エラーメッセージに利用可能なタスク名が表示されます。

### 挙動

- `lnix test` は、途中で失敗してもすべてのコマンドを実行します。1 つでも失敗すると、0 以外の終了コードを返します。
- `{{.CLI_ARGS}}` の無いタスクに引数を渡すと、LazyNix は警告を表示します。コマンドは変更せずに実行します。

## `task:` と `test:` の違い

| 項目 | `task:` | `test:` |
| ---- | ------- | ------- |
| 形式 | 名前付きの map (`name -> { description, commands }`) | コマンドのリスト |
| `description` | 使える | 使えない |
| `{{.CLI_ARGS}}` | コマンドラインで渡した引数に置き換わる | 置き換わらない |
| 主な用途 | 開発作業 (fmt / lint / migrate) | CI や pre-commit での一括実行 |

名前で呼び出し、引数も渡したいワークフローには `task:` を使います。
手元と CI で同じ検証をまとめて実行したいときは `test:` を使います。
