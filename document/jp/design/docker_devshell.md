# Design: Docker DevShell (Nix-Native OCI Image & Runtime Switching)

> **ステータス**: Implemented

## Goal

ホストに Nix を導入済みのユーザーに対し、**Docker コンテナによる実行環境の隔離**を提供する。

LazyNix の `lazynix.yaml` から生成される `flake.nix` に、従来の `devShells.default` に加えて Nix Native な OCI/Docker イメージ定義 (`packages.docker`) を常時出力する。ユーザーは `lazynix.yaml` の `runtime` 設定または CLI フラグ (`--docker` / `--nix`) によって、Nix Native な DevShell と Docker で隔離された DevShell をシームレスに切り替えられる。

### 背景と動機

- `nix develop` はツールチェーンの再現性を暗号学的に保証するが、ホストのファイルシステム・環境変数・ネットワーク・OS (macOS / Linux) からのプロセス隔離は行わない。
- ホスト環境を汚したくないケース、Linux 本番環境と同一の OS / アーキテクチャで検証したいケース (例: Apple Silicon Mac 上での `x86_64-linux` 実行)、サンドボックス内で安全にタスクやテストを回したいケースでは、Docker による隔離が有効である。
- LazyNix の設計思想 (`document/jp/philosophy.md`) に従い、以下を満たす設計とする:
  1. **YAML のみによる宣言**: ユーザーは `Dockerfile` や Nix の `dockerTools` 式を手書きしない。
  2. **焦点を絞ったスコープ**: 本番デプロイ用イメージビルドではなく、開発環境 (DevShell) の隔離実行に特化する。
  3. **脱出経路 (ロックインなし)**: 生成された `flake.nix` の `packages.docker` は標準的な Nix flake 出力であり、`nix build .#docker && docker load < result` だけで LazyNix なしでも利用できる。

---

## Design Decisions

| # | 項目 | 決定 |
|---|---|---|
| 1 | イメージ生成方式 | `flake.nix` 内に `dockerTools.buildLayeredImage` を用いた `packages.docker` を出力 (方式 A) |
| 2 | `packages.docker` の出力タイミング | **常時出力**。`lazynix.yaml` を編集せずいつでも `--docker` で切り替えられるようにする |
| 3 | ランタイム切り替え | `devShell.runtime` (`nix` \| `docker`, デフォルト `nix`) と CLI フラグ `--docker` / `--nix` (CLI 優先) |
| 4 | ターゲット OS / Arch 選択 | `devShell.docker.os` (デフォルト `linux`) と `devShell.docker.arch` (`x86_64`/`amd64` \| `aarch64`/`arm64`, 省略時はホスト arch に自動追従) |
| 5 | Darwin (macOS) / クロス arch 対応 | `flake.nix` 側で `lazynixDockerTargetSystem` を Linux へ解決し、`dockerTools.buildLayeredImage`・静的ファイル・symlink 生成はホスト側 `stablePackages` で実行、`architecture` をターゲットに合わせて明示指定する。ターゲット Linux パッケージがバイナリキャッシュにある限り Linux builder なしでビルド可能とし、未キャッシュのソースビルド時のみ Linux builder の案内を出す |
| 6 | DevShell セマンティクス再現 | `lazynixShellHookScript` を `devShells.default` と `lazynixDockerInitScript` で単一ソース共有し、ホスト側 `writeTextFile`（shebang はターゲット Linux 側の `bashInteractive`）の entrypoint で `dotenv` → `envvar` → `shellAlias` → `shellHook` → `LAZYNIX_TEST_MODE` を同一順序で実行 |
| 7 | ベースツール同梱 | ベースイメージを持たない `buildLayeredImage` にターゲット Linux の `bashInteractive` / `coreutils` / `gnugrep`、ホスト側で生成した `/bin/sh`・`/usr/bin/env` symlink・`caCertificates`・`fakeNss` と `/tmp`・`/root`・`/home/lazynix` (`1777`)・書き込み可能な `/etc/passwd`・`/etc/group` (`0666`) を自動付与 |
| 8 | イメージロード最適化 | `nix build --no-link --print-out-paths .#docker` のストアパスハッシュをタグキー (`lazynix-docker-devshell:<store-hash>`) に `docker image inspect` を行い、既存イメージなら `docker load` をスキップ |
| 9 | 一意な識別子と `FlakeReader` 非干渉 | Rust 型・関数名および Nix バインディング名 (`lazynixDocker*`) は長くなっても一意な名前とする。`devShells.default` 側の `pinnedPkgs-*` を維持し、Docker 側は `lazynixDockerPinnedPkgs-*` で完全分離 |
| 10 | ビジネスロジックとシステムロジックの分離 | キャッシュタグ導出・`docker load` 出力解析・エラー分類・`docker run` 引数構築はすべて `lnix-domain` の純粋関数に置き、`lnix-infra` はサブプロセス起動・TTY 判定・パス正規化・ホスト UID/GID 取得・ホスト環境変数存在確認のみを担う |
| 11 | 非 root 実行 (`docker.user`) | イメージに UID を埋め込まず、`--user <uid>:<gid>` + `-e HOME=/home/lazynix` で起動し、entrypoint 先頭で未登録 UID/GID を `/etc/passwd`・`/etc/group` へ動的追記する (OpenShift 方式) |
| 12 | 追加マウント (`docker.volumes`) | 短縮文字列 (`"src:dst"`) を禁止し、`type: volume` / `type: bind` の構造化オブジェクトのみ許可する。ワークスペース外の `bind` にはセキュリティ・移植性警告を出す |
| 13 | ワークスペース内の秘匿 (`docker.hiddenPaths`) | ワークスペースのマウントに、ファイルは `/dev/null`、ディレクトリは `tmpfs` を読み取り専用で重ねる。ホスト側のファイルは変更しない |
| 14 | Git の所有者検査 | bind マウントの所有者はコンテナの UID と一致しないことがある。イメージの `/etc/gitconfig` で `docker.workdir` とその配下を `safe.directory` に登録する |

---

## Schema Design

### `lazynix.yaml` の設定例

#### 最小構成 (既存 YAML は変更不要)

`runtime` も `docker` セクションも省略できる。省略時は `runtime: nix` となり、`lnix develop --docker` 指定時のみデフォルト設定で Docker 隔離実行される。

```yaml
devShell:
  package:
    stable:
      - name: python312
      - name: uv
```

#### Docker をデフォルトランタイムとし、プラットフォームと隔離オプションを指定する例

```yaml
devShell:
  allowUnfree: true
  runtime: docker
  docker:
    os: linux
    arch: x86_64
    workdir: /workspace
    network: bridge
    readonly: false
    user: host
    ports:
      - "127.0.0.1:8080:8080"
    passEnv:
      - GITHUB_TOKEN
    volumes:
      - type: volume
        source: devshell-uv-cache
        target: /home/lazynix/.cache/uv
      - type: bind
        source: ~/.gitconfig
        target: /home/lazynix/.gitconfig
        readonly: true
        optional: true
  package:
    stable:
      - name: python312
      - name: uv
    unstable: []
    pinned: []
  shellHook:
    - "echo Ready in isolated DevShell"
```

### フィールド仕様

| フィールド | 型 | デフォルト | 説明 |
|---|---|---|---|
| `devShell.runtime` | `DevShellRuntime` (`"nix"` \| `"docker"`) | `"nix"` | デフォルトの実行ランタイム |
| `devShell.docker` | `Option<DockerContainerConfig>` | デフォルト値一式 | Docker 実行・イメージ生成時の設定 (`runtime: nix` でも `--docker` 時に適用) |
| `devShell.docker.os` | `DockerTargetOs` | `"linux"` | コンテナのターゲット OS。現時点では `"linux"` のみサポート |
| `devShell.docker.arch` | `Option<DockerTargetArch>` | `None` (ホスト追従) | コンテナのターゲット CPU アーキテクチャ。`"x86_64"` (別名 `"amd64"`) / `"aarch64"` (別名 `"arm64"`) |
| `devShell.docker.workdir` | `DockerWorkdirPath` | `"/workspace"` | コンテナ内の作業ディレクトリおよびプロジェクトマウント先 |
| `devShell.docker.network` | `DockerNetworkMode` | `"bridge"` | `docker run --network` に渡すネットワークモード (例: `"none"` でネットワーク完全遮断) |
| `devShell.docker.ports` | `Vec<DockerPortMapping>` | `[]` | `docker run -p` に渡すポートフォワーディング一覧 (例: `"8080:8080"`)。`network` が `"none"` か `"host"` のときは Docker がポート公開を捨てるため、LazyNix は警告を出す |
| `devShell.docker.readonly` | `bool` | `false` | `true` のときプロジェクトワークスペースを read-only (`--mount ...,readonly`) でマウントする。`docker.workdir` 配下を `volumes` の `target` にする場合、マウント先ディレクトリをホスト側に作成しておく必要がある (read-only マウント上に Docker がマウント先を作れないため) |
| `devShell.docker.user` | `DockerContainerUser` | `"root"` | コンテナ実行ユーザー。`"root"` / `"host"` (ホストの `uid:gid` を自動取得) / `"<uid>:<gid>"`。非 0 の UID 指定時は `HOME=/home/lazynix` を設定する |
| `devShell.docker.passEnv` | `Vec<EnvVarName>` | `[]` | ホスト環境変数を `-e <NAME>` でコンテナへ明示的透過する (値は CLI 引数へ載せない)。ホストに未定義の変数は警告のみ出してスキップする。コンテナ側で LazyNix・イメージが設定する `HOME`・`PATH`・`SSL_CERT_FILE`・`NIX_SSL_CERT_FILE`・`LAZYNIX_TEST_MODE` は指定できない |
| `devShell.docker.volumes` | `Vec<DockerVolumeMount>` | `[]` | 追加マウント一覧 (構造化オブジェクトのみ)。`type: volume` (`source`, `target`, `readonly`) または `type: bind` (`source`, `target`, `readonly`, `optional`) |
| `devShell.docker.hiddenPaths` | `Vec<DockerHiddenPath>` | `[]` | コンテナから隠すファイルとディレクトリ。`lazynix.yaml` からの相対パスで書く。シンボリックリンクはリンク先を隠す。リンク先がワークスペース外なら、マウントされないため何もしない |

> **非 root 実行とマウント先の権限**
>
> - Docker は、イメージに存在しないマウント先と祖先ディレクトリをすべて `root:root` (`0755`) で作成する。
> - LazyNix は `type: volume` の `target` とそのすべての祖先ディレクトリ、`type: bind` の `target` のすべての祖先ディレクトリを、イメージ内に `1777` で事前作成する。イメージに既にあるディレクトリは変更しない。
> - ファイルを 1 つも含まない Named Volume をマウントすると、Docker はイメージ側ディレクトリの内容と権限をボリュームへコピーする。そのため `user: host` でも書き込める。
> - LazyNix 以外のコンテナ (`docker run` で手動起動したものなど) で先に使い、ファイルが書き込まれたボリューム (`source` が同じ名前のもの) には、Docker はコピーを行わない。そのボリュームの最上位ディレクトリは `root:root` (`0755`) のままになるため、`docker volume rm <name>` で削除し、作り直す必要がある。

> **`/etc/passwd`・`/etc/group` の権限 (`0666`)**: 任意 UID の動的追記 (OpenShift 方式) のため、イメージ内の両ファイルは `user` の設定によらず書き込み可能になる。イメージには setuid バイナリが含まれないため権限昇格には直結しないが、コンテナ内プロセスがユーザー情報を書き換えられる点はトレードオフとして受け入れている。

> **今後の拡張候補**: `docker.shmSize`、`docker.cpus`、`docker.memory`、`docker.extraHosts`、`docker.gpus`。

### Rust 型定義 (`lnix-domain`)

#### 値オブジェクト (`crates/lnix-domain/src/values/`)

既存の `PackageName` や `EnvVarName` と同様に、構築時 (YAML デシリアライズ時) に不変条件を検証し、不正な値が Nix 式や `docker` サブプロセスへ流れることを防ぐ。

- `DockerTargetArch`: `X86_64` / `Aarch64` (`amd64` / `arm64` エイリアスを正規化、`as_nix_arch()` と `as_docker_platform_arch()` を提供)。
- `DockerTargetOs`: `Linux` (現在 `linux` のみ許可し、非対応 OS は `ParseError::UnsupportedDockerTargetOs` を返す)。
- `DockerWorkdirPath`: `/` 始まりの絶対パスであり、ASCII 英数字・`/`・`_`・`-`・`.` のみを含み、`..` セグメントを含まないこと。
- `DockerNetworkMode`: ASCII 英数字始まりで ASCII 英数字・`_`・`.`・`-` のみで構成されること。
- `DockerPortMapping`: `[HOST_IP:]HOST_PORT:CONTAINER_PORT[/tcp|/udp]` 形式かつポート番号が `1..=65535` であること。
- `DockerContainerUser`: `"root"` / `"host"` / 数値 `"<uid>:<gid>"`。
- `DockerVolumeName`: Docker Named Volume 命名規則 (`[a-zA-Z0-9][a-zA-Z0-9_.-]*`)。
- `DockerVolumeTargetPath`: `/` 始まりの正規化絶対パスであり、`/nix`・`/bin`・`/sbin`・`/usr`・`/proc`・`/sys`・`/dev`・`/lib`・`/lib64` 配下および `/etc` 自体を禁止。
- `DockerBindSourcePath`: 長さ 0 の文字列・スペースのみの文字列・NUL/改行文字・`$` 始まり (環境変数参照は展開しないため) を禁止したホスト側パス表現。
- `DockerHiddenPath`: ワークスペース内を指す相対パス。`..`・`~` 始まり・`$` 始まり・`*`・`?`・制御文字を禁止する。展開されない記法を受理すると、隠したつもりのファイルが見えたままになるため。

#### 設定 AST (`crates/lnix-domain/src/definition/`)

- `DevShellRuntime`: `Nix` (default) | `Docker`
- `DockerVolumeMount`: `#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]` の `Volume` / `Bind` enum。
- `DockerContainerConfig`: `os`, `arch`, `workdir`, `network`, `ports`, `readonly`, `user`, `pass_env`, `volumes`, `hidden_paths`、および純粋導出メソッド `explicit_nix_target_system()` / `explicit_docker_platform()`。
- `DevShell`: `runtime: DevShellRuntime`, `docker: Option<DockerContainerConfig>`, `effective_docker_config()`。

### バリデーションルール

| 検証箇所 | 条件 | エラー / 診断 |
|---|---|---|
| `DockerTargetArch::try_from` | `x86_64`, `amd64`, `aarch64`, `arm64` 以外 | `ParseError::InvalidDockerTargetArch(val)` |
| `DockerTargetOs::try_from` | `linux` 以外 (例: `darwin`, `windows`) | `ParseError::UnsupportedDockerTargetOs(val)` |
| `DockerWorkdirPath::try_from` | 絶対パスでない、`..` を含む、または禁止文字を含む | `ParseError::InvalidDockerWorkdirPath(val)` |
| `DockerNetworkMode::try_from` | ネットワーク名構文違反 | `ParseError::InvalidDockerNetworkMode(val)` |
| `DockerPortMapping::try_from` | ポートマッピング構文違反・範囲外ポート | `ParseError::InvalidDockerPortMapping(val)` |
| `DockerContainerUser::try_from` | `root` / `host` / 数値 `UID:GID` 以外 | `ParseError::InvalidDockerUser(val)` |
| `DockerVolumeName::try_from` | Named Volume 命名規則違反 | `ParseError::InvalidDockerVolumeName(val)` |
| `DockerVolumeTargetPath::try_from` | 非絶対パス・禁止文字・予約システムディレクトリ | `ParseError::InvalidDockerVolumeTargetPath(val)` |
| `DockerBindSourcePath::try_from` | 長さ 0 の文字列、NUL・改行を含む、または `$` で始まる | `ParseError::InvalidDockerBindSourcePath(val)` |
| `validate_config` | `docker.volumes` の `target` 重複、または `docker.workdir` との衝突 | `ValidationError::DuplicateDockerVolumeTarget` / `DockerVolumeTargetConflictsWithWorkdir` |
| `validate_config` | `docker.passEnv` に予約変数 (`HOME`・`PATH`・`SSL_CERT_FILE`・`NIX_SSL_CERT_FILE`・`LAZYNIX_TEST_MODE`) を含む | `ValidationError::ReservedDockerPassEnv` |
| `DockerHiddenPath::try_from` | ワークスペース内の相対パスでない、またはグロブ文字を含む | `ParseError::InvalidDockerHiddenPath(val)` |
| `validate_config` | `docker.volumes` の `target` が `docker.hiddenPaths` と同じか、その配下にある | `ValidationError::DockerVolumeTargetInsideHiddenPath` |
| `diagnose_docker_hidden_paths` | Docker 実行時に `env.dotenv` または `shellAlias` が `docker.hiddenPaths` で隠れている | `Diagnostic::DockerHiddenDotenvPath` / `Diagnostic::DockerHiddenShellAliasPath` (非致命の警告) |
| `resolve_runtime_options` | `docker.hiddenPaths` のパスがホストに存在しない | `Diagnostic::DockerHiddenPathNotFound` (警告してスキップ) |
| `diagnose_docker_unmounted_host_paths` | Docker 実行時に `env.dotenv` または `shellAlias` が `/`, `~/`, `..` 等のワークスペース外を指す | `Diagnostic::DockerUnmountedDotenvPath(path)` / `Diagnostic::DockerUnmountedShellAliasPath(path)` (非致命の警告) |
| `diagnose_docker_host_bind_mounts` | Docker 実行時に `docker.volumes` の `type: bind` が `/`, `~/`, `..` 等のワークスペース外を指す | `Diagnostic::DockerBindMountOutsideWorkspace { source, target, readonly }` (セキュリティ・移植性警告) |
| `resolve_runtime_options` | `docker.passEnv` にホスト未定義変数がある / `optional: true` の `bind` 元が存在しない | `Diagnostic::DockerMissingPassEnv` / `Diagnostic::DockerOptionalBindMountSkipped` (警告してスキップ) |
| `resolve_runtime_options` | `optional: false` の `bind` 元が存在しない | `DockerExecutionError::BindMountSourceNotFound` (イメージビルド前に Fail-Fast) |

---

## Flake Generation

### `lazynixDockerTargetSystem` の決定ロジック

生成される `flake.nix` の `flake-utils.lib.eachDefaultSystem (system: ...)` 内で、Docker イメージ用の Nix システム識別子 `lazynixDockerTargetSystem` を次のように決定する。

| `devShell.docker.arch` | `devShell.docker.os` | 生成される `lazynixDockerTargetSystem` 式 |
|---|---|---|
| 未指定 (`None`) | `linux` | `builtins.replaceStrings [ "darwin" ] [ "linux" ] system` |
| `x86_64` / `amd64` | `linux` | `"x86_64-linux"` |
| `aarch64` / `arm64` | `linux` | `"aarch64-linux"` |

- Linux ホストで `lazynixDockerTargetSystem == system` となる場合は、既存の `stablePackages` / `unstablePackages` / `pinnedPkgs-*` をそのまま再利用し、無駄な二重 `import` を避ける。
- macOS ホストやクロスアーキテクチャ指定で `lazynixDockerTargetSystem != system` となる場合は、`system = lazynixDockerTargetSystem;` で各 nixpkgs input を `import` して Linux パッケージセットを構築する。
- Nix は遅延評価であるため、`nix develop` の実行時には `packages.docker` や `lazynixDockerStablePackages` は評価されない。

### 生成される `flake.nix` の例

`devShell.docker.arch: x86_64`、pinned パッケージ (`go@1.21.13`) を含む場合の出力例:

```nix
# Generated by LazyNix - DO NOT EDIT MANUALLY
# This file is automatically generated from lazynix.yaml
# To make changes, edit lazynix.yaml and run: lnix develop

{
  description = "DevShell generated by LazyNix";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
    nixpkgs-unstable.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    nixpkgs--go--1-21-13.url = "github:NixOS/nixpkgs/5ed627539ac84809c78b2dd6d26a5cebeb5ae269";
  };

  outputs = { self, nixpkgs, nixpkgs-unstable, flake-utils, nixpkgs--go--1-21-13 }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        stablePackages = import nixpkgs {
          inherit system;
          config.allowUnfree = true;
        };
        unstablePackages = import nixpkgs-unstable {
          inherit system;
          config.allowUnfree = true;
        };
        pinnedPkgs-go-1-21-13 = import nixpkgs--go--1-21-13 {
          inherit system;
          config.allowUnfree = true;
        };
        lazynixDockerTargetSystem = "x86_64-linux";
        lazynixDockerStablePackages =
          if lazynixDockerTargetSystem == system then stablePackages
          else import nixpkgs {
            system = lazynixDockerTargetSystem;
            config.allowUnfree = true;
          };
        lazynixDockerUnstablePackages =
          if lazynixDockerTargetSystem == system then unstablePackages
          else import nixpkgs-unstable {
            system = lazynixDockerTargetSystem;
            config.allowUnfree = true;
          };
        lazynixDockerPinnedPkgs-go-1-21-13 =
          if lazynixDockerTargetSystem == system then pinnedPkgs-go-1-21-13
          else import nixpkgs--go--1-21-13 {
            system = lazynixDockerTargetSystem;
            config.allowUnfree = true;
          };
        lazynixShellHookScript = ''
            echo Ready in isolated DevShell
        '';
        lazynixDockerInitScript = stablePackages.writeText "lazynix-docker-init.sh" lazynixShellHookScript;
        lazynixDockerEntrypoint = stablePackages.writeTextFile {
          name = "lazynix-docker-entrypoint";
          destination = "/bin/lazynix-docker-entrypoint";
          executable = true;
          checkPhase = ''
            ${stablePackages.bash}/bin/bash -n "$target"
          '';
          text = ''
            #!${lazynixDockerStablePackages.bashInteractive}/bin/bash
            lazynix_docker_uid=$(${lazynixDockerStablePackages.coreutils}/bin/id -u)
            lazynix_docker_gid=$(${lazynixDockerStablePackages.coreutils}/bin/id -g)
            if [ -w /etc/passwd ] && ! ${lazynixDockerStablePackages.gnugrep}/bin/grep -q "^[^:]*:[^:]*:''${lazynix_docker_uid}:" /etc/passwd 2>/dev/null; then
              printf 'lazynix:x:%s:%s:LazyNix User:%s:/bin/bash\n' "$lazynix_docker_uid" "$lazynix_docker_gid" "''${HOME:-/home/lazynix}" >> /etc/passwd 2>/dev/null || true
            fi
            if [ -w /etc/group ] && ! ${lazynixDockerStablePackages.gnugrep}/bin/grep -q "^[^:]*:[^:]*:''${lazynix_docker_gid}:" /etc/group 2>/dev/null; then
              printf 'lazynix:x:%s:\n' "$lazynix_docker_gid" >> /etc/group 2>/dev/null || true
            fi
            unset lazynix_docker_uid lazynix_docker_gid
            if [ "$#" -eq 0 ]; then
              exec ${lazynixDockerStablePackages.bashInteractive}/bin/bash --rcfile ${lazynixDockerInitScript} -i
            else
              lazynix_docker_saved_args=("$@")
              set --
              source ${lazynixDockerInitScript}
              set -- "''${lazynix_docker_saved_args[@]}"
              unset lazynix_docker_saved_args
              exec "$@"
            fi
          '';
        };
        lazynixDockerBinSh = stablePackages.runCommand "lazynix-docker-bin-sh" { } ''
          mkdir -p $out/bin
          ln -s ${lazynixDockerStablePackages.bashInteractive}/bin/bash $out/bin/sh
        '';
        lazynixDockerUsrBinEnv = stablePackages.runCommand "lazynix-docker-usr-bin-env" { } ''
          mkdir -p $out/usr/bin
          ln -s ${lazynixDockerStablePackages.coreutils}/bin/env $out/usr/bin/env
        '';
      in
      {
        devShells.default = stablePackages.mkShell {
          buildInputs = [
            # Stable packages
            stablePackages.python312
            # Pinned packages
            pinnedPkgs-go-1-21-13.go_1_21
          ];

          shellHook = lazynixShellHookScript;
        };

        packages.docker = stablePackages.dockerTools.buildLayeredImage {
          name = "lazynix-docker-devshell";
          tag = "latest";
          architecture = "amd64";
          contents = [
            # Pinned packages
            lazynixDockerPinnedPkgs-go-1-21-13.go_1_21
            # Stable packages
            lazynixDockerStablePackages.python312
            # Base runtime packages for isolated Docker DevShell
            lazynixDockerStablePackages.bashInteractive
            lazynixDockerStablePackages.coreutils
            lazynixDockerStablePackages.gnugrep
            lazynixDockerBinSh
            lazynixDockerUsrBinEnv
            stablePackages.dockerTools.caCertificates
            stablePackages.dockerTools.fakeNss
            lazynixDockerEntrypoint
          ];
          extraCommands = ''
            mkdir -p -m 1777 tmp
            mkdir -p -m 0700 root
            mkdir -p -m 1777 home/lazynix
            mkdir -p -m 0755 etc
            rm -f etc/passwd etc/group
            cat ${stablePackages.dockerTools.fakeNss}/etc/passwd > etc/passwd
            cat ${stablePackages.dockerTools.fakeNss}/etc/group > etc/group
            chmod 0666 etc/passwd etc/group
            printf '[safe]\n\tdirectory = %s\n\tdirectory = %s\n' '/workspace' '/workspace/*' > etc/gitconfig
          '';
          config = {
            Entrypoint = [ "${lazynixDockerEntrypoint}/bin/lazynix-docker-entrypoint" ];
            WorkingDir = "/workspace";
            Env = [
              "HOME=/root"
              "LANG=C.UTF-8"
              "NIX_SSL_CERT_FILE=${stablePackages.cacert}/etc/ssl/certs/ca-bundle.crt"
              "PATH=/bin:/sbin:/usr/bin:/usr/sbin"
              "SSL_CERT_FILE=${stablePackages.cacert}/etc/ssl/certs/ca-bundle.crt"
              "TERM=xterm-256color"
            ];
          };
        };
      }
    );
}
```

### `FlakeReader` との互換性

`FsFlakeReader` (`crates/lnix-infra/src/persistence/flake_reader.rs`) は生成済み `flake.nix` から pinned の解決結果キャッシュを読み戻す際、`PINNED_INPUT_PREFIX = "nixpkgs--"` と `PINNED_BINDING_PREFIX = "pinnedPkgs-"` で行を照合する。Docker 側のバインディングには `DOCKER_PINNED_BINDING_PREFIX = "lazynixDockerPinnedPkgs-"` を用い、プレフィックス非衝突の不変条件をユニットテストで強制する。

---

## CLI & Runtime Resolution

### CLI フラグ (`RuntimeSelectionArgs`)

`develop`, `run`, `test`, `task` の 4 サブコマンドに相互排他フラグ `--docker` / `--nix` を提供する。

| CLI フラグ | `devShell.runtime` | 選択されるランタイム (`resolve_effective_dev_shell_runtime`) |
|---|---|---|
| `--docker` | (任意) | `DevShellRuntime::Docker` |
| `--nix` | (任意) | `DevShellRuntime::Nix` |
| なし | `docker` | `DevShellRuntime::Docker` |
| なし | `nix` (または省略) | `DevShellRuntime::Nix` |

---

## Execution Flow & Isolation Model

1. **Docker デーモン到達確認 (`docker info`)**: 重い `nix build` を走らせる前に `docker` CLI の存在とデーモン稼働を確認し、未起動なら即座にエラーを返す (Fail-Fast)。
2. **Nix イメージビルド (`nix build .#docker --no-link --print-out-paths`)**: 出力されたストアパス `/nix/store/<32-char-hash>-lazynix-docker-devshell.tar.gz` から一意なキャッシュタグ `lazynix-docker-devshell:<32-char-hash>` を導出する。
3. **キャッシュ照合と条件付きロード (`docker image inspect`)**: 該当タグがローカル Docker に存在すれば `docker load` をスキップし、未ロード時のみ `docker load -i` と `docker tag` を実行する。
4. **隔離実行 (`docker run`)**:
   - `--rm --init` で終了時に自動破棄し、PID 1 としてのシグナル転送 (`SIGINT` / `SIGTERM`) とゾンビプロセス回収を保証。
   - TTY 有無に応じて `-it` / `-i` を自動選択 (パイプ・CI でも破綻しない)。
   - `arch` 明示時は `--platform <os>/<docker-arch>` を付与。
   - `--mount type=bind,source=<canonical_config_dir>,target=<workdir> -w <workdir>` によりプロジェクトディレクトリをマウントする (ホストパスに `:` や `,` が含まれても安全)。
   - プロジェクト以外のホストパス (`$HOME` を含む) は `docker.volumes` に明示したものだけをマウントする。
   - ホストの環境変数は、`docker.passEnv` に明示したものだけをコンテナへ渡す。
   - 注意: `dockerTools.buildLayeredImage` は `symlinkJoin` ベースであるため、`mkShell` 固有のビルド時 `setupHook` (自動 `PKG_CONFIG_PATH` 構築など) は実行されない。必要な環境変数は `devShell.env.envvar` または `shellHook` で明示する。

---

## Crate-Level Architecture

| クレート | 主なモジュールと責務 |
|---|---|
| `lnix-domain` | `values/docker_*` (値オブジェクト)、`definition/docker.rs` (`DevShellRuntime`, `DockerContainerConfig`)、`service/flake/docker.rs` (`packages.docker` レンダリング)、`service/docker_runtime.rs` (キャッシュタグ導出・出力解析・エラー分類・`docker run` 引数構築の純粋ロジック)、`interface/gateway/docker_container_runner.rs` (`DockerContainerRunner` ポート)、`DockerExecutionError` |
| `lnix-app` | `runtime.rs` (`DevShellRuntimeOverride`, `resolve_effective_dev_shell_runtime`)、`Deps::docker`、`UseCaseEvent` (`PreparingDockerImage`, `DockerImagePrepared`, `EnteringDockerDevelopShell`)、`usecase/{develop,run,test,task}.rs`、`FakeDockerContainerRunner` |
| `lnix-infra` | `gateway/docker_container_runner.rs` (`SubprocessDockerContainerRunner` — OS プロセス・TTY・パス正規化のみ)、テンプレート更新、`FsFlakeReader` 回帰テスト |
| `lnix` | `RuntimeSelectionArgs` (`--docker` / `--nix`)、`AdapterSet`、`TerminalPresenter`、CLI 結合テスト (`tests/docker_runtime_test.rs`) |
