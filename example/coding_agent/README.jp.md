# コーディングエージェントの example

[English](./README.md)

コーディングエージェント ([Codex CLI](https://github.com/openai/codex)) を Docker コンテナの中で動かす例です。
エージェントから見えるのは、ワークスペースと、設定に書いたホストのパスと環境変数だけです。秘密情報は隠せます。

## 必要なもの

- [Nix](https://nixos.org/download/)
- Docker (Docker Desktop、OrbStack、Colima、`dockerd` のいずれか)
- OpenAI の API キー

`lnix` コマンドのインストールは、[インストール方法](../../README.jp.md#インストール方法)を参照してください。

## 設定

```yaml
devShell:
  runtime: docker
  docker:
    user: host
    passEnv:
      - OPENAI_API_KEY
    hiddenPaths:
      - secret.env
    volumes:
      - type: volume
        source: lazynix-example-codex-home
        target: /home/lazynix/.codex
      - type: bind
        source: ./lazynix.yaml
        target: /workspace/lazynix.yaml
        readonly: true
      - type: bind
        source: ./.git/hooks
        target: /workspace/.git/hooks
        readonly: true
        optional: true
      - type: bind
        source: ./.git/config
        target: /workspace/.git/config
        readonly: true
        optional: true
  package:
    stable:
      - name: git
    unstable:
      - name: codex
    pinned: []
  task:
    login:
      description: "Save the API key in the Codex volume"
      commands:
        - "printenv OPENAI_API_KEY | codex login --with-api-key"
    agent:
      description: "Give one instruction to Codex"
      commands:
        - "codex exec --skip-git-repo-check --dangerously-bypass-approvals-and-sandbox {{.CLI_ARGS}}"
  test:
    - "codex --version"
    - "test ! -s secret.env"
    - "test ! -w lazynix.yaml"
```

| 設定 | 目的 |
| ---- | ---- |
| `user: host` | エージェントが書いたファイルの所有者を、root ではなく自分にする |
| `passEnv` | 書いた環境変数だけをコンテナに渡す |
| `hiddenPaths` | ワークスペースの中にある秘密情報を隠す |
| `type: volume` | コンテナを消しても Codex のログインを残す |
| `readonly: true` | エージェントによる隔離設定の書き換えと、Git フックの仕込みを防ぐ |

`secret.env` にはダミーの値が入っていて、隠れる様子を確かめられます。
自分のプロジェクトでは、`.env` のような実際の秘密情報を書いてください。

## 使い方

次のコマンドは、**このディレクトリ** (`example/coding_agent`) で実行してください。

```bash
# 隔離を確かめる (秘密情報の中身が見えず、lazynix.yaml に書き込めない)
nix run github:shunsock/lazynix -- test

# API キーを Docker の volume に保存する (初回だけ)
export OPENAI_API_KEY="..."
nix run github:shunsock/lazynix -- task login

# 指示を 1 つ出す
nix run github:shunsock/lazynix -- task agent "Write a hello world script in bash"

# コンテナに入り、対話形式で `codex` を使う
nix run github:shunsock/lazynix -- develop
```

`agent` タスクは、Codex 自身の承認とサンドボックスを無効にします。代わりにコンテナが隔離を担います。
`--nix` を付けるとホスト上で直接動くため、このタスクには付けないでください。

## 守られるもの

- 隠したファイルは中身が 0 バイトに見え、隠したディレクトリには何も入っていないように見えます。隠したファイルへの書き込みは捨てられ、隠したディレクトリへの書き込みは失敗します。ホスト側のファイルは変わりません。
- `hiddenPaths` には、`lazynix.yaml` からの相対パスを 1 つずつ書きます。`**/.env` のように `*` や `?` を含むパスはエラーになります。存在しないパスには警告だけを表示します。
- `.git` の読み取り専用マウントは、このディレクトリに `.git` が無いため `optional` にしています。リポジトリの最上位に `lazynix.yaml` を置くと有効になります。
- `git push -u` のように `.git/config` を書き換えるコマンドは、コンテナの中では失敗します。

## 守られないもの

- `hiddenPaths` が効くのは Docker で動かすときだけです。`lnix develop --nix` では隠れません。
- 渡した API キーは、エージェントから読めます。利用額に上限を付けたキーを使ってください。
- 既定の `network: bridge` では、エージェントが読めるものはすべて外部へ送信できます。
- Git の履歴は読めます。一度でもコミットした秘密情報は守れません。Git で管理しているファイルを隠すと、コンテナの中では変更または削除されたように見えます。
- 隠したファイルと読み取り専用のファイルを除き、ワークスペースのファイルは書き換えられます。ホストで実行する前に、変更内容を確認してください。
- Git の worktree と submodule では、`.git` をマウントできず LazyNix がエラーで停止します。通常の clone で使ってください。

## ほかのエージェントを使う

パッケージの `codex` を、目的のエージェントのパッケージに置き換えてください。
`passEnv`、volume の `target`、タスクも、そのエージェントに合わせて変更します。

`claude-code` は unfree パッケージなので、`allowUnfree: true` も必要です。
Nix の公式バイナリキャッシュに無いため、macOS でビルドするには Linux builder が必要です。

## 参考

- [Docker による隔離の example](../docker/README.jp.md): Docker のほかの設定
