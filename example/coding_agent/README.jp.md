# コーディングエージェントの example

[English](./README.md)

コーディングエージェントを Docker コンテナの中で動かす例です。
エージェントから見えるのは、ワークスペースと、設定に書いたホストのパスと環境変数だけです。秘密情報は隠せます。

| ディレクトリ | エージェント |
| ------------ | ------------ |
| [claude_code](./claude_code/lazynix.yaml) | [Claude Code](https://code.claude.com/docs/ja/overview) |
| [codex](./codex/lazynix.yaml) | [Codex CLI](https://github.com/openai/codex) |

## 必要なもの

- [Nix](https://nixos.org/download/)
- Docker (Docker Desktop、OrbStack、Colima、`dockerd` のいずれか)
- Claude Code を使う場合: Claude のサブスクリプションか、Anthropic の API キー
- Codex CLI を使う場合: OpenAI の API キー

macOS で Claude Code を使うには、Nix の Linux builder も必要です。
`claude-code` は unfree パッケージで、Nix の公式バイナリキャッシュに無いためです。

`lnix` コマンドのインストールは、[インストール方法](../../README.jp.md#インストール方法)を参照してください。

## 設定

Claude Code 用の設定です。[Codex CLI 用の設定](./codex/lazynix.yaml)も、隔離の方法は同じです。
違うのは、パッケージ、ログイン方法、環境変数だけです。

```yaml
devShell:
  allowUnfree: true
  runtime:
    docker:
      user: host
      passEnv:
        - ANTHROPIC_API_KEY
        - CLAUDE_CODE_OAUTH_TOKEN
      hiddenPaths:
        - secret.env
      volumes:
        - type: volume
          source: lazynix-example-claude-home
          target: /home/lazynix/.claude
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
      - name: claude-code
    pinned: []
  env:
    envvar:
      - name: CLAUDE_CONFIG_DIR
        value: /home/lazynix/.claude
  task:
    login:
      description: "Sign in and keep the login in the Claude Code volume"
      commands:
        - "claude auth login"
    agent:
      description: "Give one instruction to Claude Code"
      commands:
        - "claude --dangerously-skip-permissions -p {{.CLI_ARGS}}"
  test:
    - "claude --version"
    - "test ! -s secret.env"
    - "test ! -w lazynix.yaml"
```

| 設定 | 目的 |
| ---- | ---- |
| `user: host` | エージェントが書いたファイルの所有者を、root ではなく自分にする |
| `passEnv` | 書いた環境変数だけをコンテナに渡す |
| `hiddenPaths` | ワークスペースの中にある秘密情報を隠す |
| `type: volume` | コンテナを消してもログインを残す |
| `readonly: true` | エージェントによる隔離設定の書き換えと、Git フックの仕込みを防ぐ |
| `CLAUDE_CONFIG_DIR` | Claude Code の設定をすべて volume の中に置く |

`secret.env` にはダミーの値が入っていて、隠れる様子を確かめられます。
自分のプロジェクトでは、`.env` のような実際の秘密情報を書いてください。

## 使い方

次のコマンドは、このリポジトリを clone し、その最上位で実行してください。

### Claude Code

```bash
cd example/coding_agent/claude_code

# 隔離を確かめる (秘密情報の中身が見えず、lazynix.yaml に書き込めない)
nix run github:shunsock/lazynix -- test

# Claude のサブスクリプションでログインする (初回だけ)
nix run github:shunsock/lazynix -- task login

# 指示を 1 つ出す
nix run github:shunsock/lazynix -- task agent "Write a hello world script in bash"

# コンテナに入り、対話形式で `claude` を使う
nix run github:shunsock/lazynix -- develop
```

ログインの代わりに、ホストで環境変数を設定しても使えます。
使えるのは `ANTHROPIC_API_KEY` か、`claude setup-token` で作った `CLAUDE_CODE_OAUTH_TOKEN` です。
`ANTHROPIC_API_KEY` はサブスクリプションより優先されます。サブスクリプションを使う場合は設定を外してください。

### Codex CLI

```bash
cd example/coding_agent/codex

# 隔離を確かめる
nix run github:shunsock/lazynix -- test

# API キーを Docker の volume に保存する (初回だけ)
export OPENAI_API_KEY="..."
nix run github:shunsock/lazynix -- task login

# 指示を 1 つ出す
nix run github:shunsock/lazynix -- task agent "Write a hello world script in bash"
```

`agent` タスクは、エージェント自身の承認を無効にします。代わりにコンテナが隔離を担います。
ホストで動かさないために、`runtime` には `nix` を宣言しないでください。
この example は `docker` だけを宣言しているので、`--nix` を付けるとホストでは動かず、エラーになります。

## 守られるもの

- 隠したファイルは中身が 0 バイトに見え、隠したディレクトリには何も入っていないように見えます。隠したファイルへの書き込みは捨てられ、隠したディレクトリへの書き込みは失敗します。ホスト側のファイルは変わりません。
- `hiddenPaths` には、`lazynix.yaml` からの相対パスを 1 つずつ書きます。`**/.env` のように `*` や `?` を含むパスはエラーになります。存在しないパスには警告だけを表示します。
- `.git` の読み取り専用マウントは、example のディレクトリに `.git` が無いため `optional` にしています。リポジトリの最上位に `lazynix.yaml` を置くと有効になります。
- このマウントが有効なとき、`git push -u` のように `.git/config` を書き換えるコマンドはコンテナの中で失敗します。

## 守られないもの

- `hiddenPaths` が効くのは Docker で動かすときだけです。ホストでは隠れません。`docker` だけを宣言していれば、`lnix develop --nix` はエラーになります。`nix` も宣言すると、`--nix` はホストで動き、何も隠れません。
- 渡した API キーと volume に保存したログインは、エージェントから読めます。信頼できるリポジトリだけで使い、API キーには利用額の上限を付けてください。
- 既定の `network: bridge` では、エージェントが読めるものはすべて外部へ送信できます。
- Git の履歴は読めます。一度でもコミットした秘密情報は守れません。Git で管理しているファイルを隠すと、コンテナの中では変更または削除されたように見えます。
- 隠したファイルと読み取り専用のファイルを除き、ワークスペースのファイルは書き換えられます。ホストで実行する前に、変更内容を確認してください。
- Git の worktree と submodule の最上位では、`.git` をマウントできず LazyNix がエラーで停止します。通常の clone で使ってください。

## ほかのエージェントを使う

`package.unstable` のパッケージを、目的のエージェントのパッケージに置き換えてください。
`passEnv`、volume の `target`、タスクも、そのエージェントに合わせて変更します。

## 参考

- [Docker による隔離の example](../docker/README.jp.md): Docker のほかの設定
