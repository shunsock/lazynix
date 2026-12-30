# LazyNix の example 集

[English](./README.md)

各ディレクトリは、そのまま動かせる小さなプロジェクトです。機能の詳細は、それぞれの README で説明します。

| example | 内容 |
| ------- | ---- |
| [getting-started](./getting-started/README.jp.md) | Python を使った標準的な設定 |
| [env](./env/README.jp.md) | 環境変数と dotenv ファイル |
| [task-and-test](./task-and-test/README.jp.md) | 名前付きタスクとテスト |
| [change_alias](./change_alias/README.jp.md) | シェルのエイリアス |
| [direnv](./direnv/README.jp.md) | direnv との連携、zsh と fish の利用 |
| [pinned](./pinned/README.jp.md) | パッケージのバージョン固定 |
| [override](./override/README.jp.md) | nixpkgs の channel の差し替え |
| [docker](./docker/README.jp.md) | Docker をランタイムにする設定 |
| [coding_agent](./coding_agent/README.jp.md) | Docker で隔離した Claude Code と Codex CLI |
| [ci](./ci/README.jp.md) | GitHub Actions での検査 |

## コマンド一覧

`lnix` をインストールしていない場合は、`nix run github:shunsock/lazynix --` に読み替えてください。
各コマンドの詳しい説明は `lnix <command> --help` で確認できます。

| コマンド | 説明 | フラグ |
| -------- | ---- | ------ |
| `init` | テンプレートから `lazynix.yaml` と `flake.nix` を作る | `--force` (`-f`): 既存のファイルを上書きする |
| `update` | 開発シェルに入らず、`flake.nix` を再生成して `flake.lock` を更新する | |
| `generate` | 開発シェルに入らず、`flake.nix` を再生成する | `--check`: 書き込まずに比較する |
| `develop` | `flake.nix` を再生成し、開発シェルに入る | `--update`, `--docker`, `--nix` |
| `run [--] <command>...` | 開発シェルの中でコマンドを 1 つ実行する | `--update`, `--no-regen`, `--docker`, `--nix` |
| `test` | `devShell.test` のコマンドを実行する | `--update`, `--docker`, `--nix` |
| `task [name] [args...]` | `devShell.task` のタスクを実行する。名前を省くと一覧を表示する | `--list`, `--docker`, `--nix` |
| `lint` | 宣言したすべてのパッケージを評価できるか検査する | `--verbose` (`-v`), `--arch <target>` |
| `search <package>` | パッケージの利用可能なバージョンを調べる | `--version <semver>` (`-v`), `--json` (`-j`), `--one` (`-1`) |

複数のコマンドに共通するフラグは次のとおりです。

- `--update`: 先に `flake.lock` を更新する
- `--no-regen`: `flake.nix` の再生成を省く
- `--docker` / `--nix`: `devShell.runtime` に宣言したランタイムから選ぶ。宣言していないランタイムを指定するとエラーになる

### 設定ディレクトリ

LazyNix は、カレントディレクトリの `lazynix.yaml` と `lazynix-settings.yaml` を読みます。
場所を変えるには、`--config-dir` (`-C`) か `LAZYNIX_CONFIG_DIR` を使います。

```bash
lnix -C ./configs develop
LAZYNIX_CONFIG_DIR=./configs lnix develop
```

### 終了コード

- `run`、`task`、`test` は、実行したプロセスの終了コードをそのまま返します。
- `lint` は、検査に失敗したパッケージがあると `1` を返します。
- `generate --check` は、`flake.nix` が無いか古いと `1` を返します。

### 生成ファイルと Git

Nix は、Git が把握していないファイルを読みません。
そこで LazyNix は、Git リポジトリ内で `git add --intent-to-add` を実行します。
対象は、書き出した `flake.nix` と `flake.lock` です。
コミットする前には、改めて `git add` してください。
