<p align="center">
  <img width="512" height="256" alt="LazyNix Logo" src="./logo.png" />
</p>
<p align="center">
  <em>Providing reproducible environments for all developers</em>
</p>

LazyNixは開発者の環境に依存せず、どこでも起動できるDevShellです。

## 特徴

### ❄️ 再現可能

LazyNixのバックエンドは[Nix](https://nixos.org)です。Nixを利用すると、理論上[Dependency Hell](https://ja.wikipedia.org/wiki/%E4%BE%9D%E5%AD%98%E9%96%A2%E4%BF%82%E5%9C%B0%E7%8D%84)が発生しません。

そのお陰で多くのシステムと異なり、**新しい依存ライブラリを追加したとき**や**依存ライブラリをアップグレードしたとき**に、依存関係の衝突によるエラーが起きません。

### 🚀 始めやすい

Nixは素晴らしいツールですが、関数型言語は多くの人にとって慣れないものです。LazyNixはYAMLで設定するだけで使えます。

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
    - "echo $(python --version) ready!"
    - "echo $(uv --version) ready!"
```

簡単でしょ?

### 🗑 捨てやすい

LazyNixの成果物は `flake.nix` と `flake.lock` に残ります。自分流にカスタマイズしたくなったらこのツールを捨てて、Nixに乗り換えましょう!!

## インストール方法

[Nix](https://nixos.org/) を利用したインストールを**強く推奨**します。

### ❄️ Nix

Nixが手元に無い場合は、[公式ページ (nixos.org)](https://nixos.org/download/) からインストールしてください。

```bash
# Install from GitHub
nix profile install github:shunsock/lazynix
```

### 📦 マニュアルインストール

[GitHub Releases](https://github.com/shunsock/lazynix/releases) から直接インストールする方法です。
対応OS/アーキテクチャは、x86_64-linux, aarch64-linux, aarch64-darwin (macOS) です。

```shell
# lnix-${ARCHITECTURE_NAME}-${OS_NAME} のようにOS/アーキテクチャを指定します。
curl -L -o lnix https://github.com/shunsock/lazynix/releases/latest/download/lnix-x86_64-linux
chmod +x lnix
sudo mv lnix /usr/local/bin/
```

ソースコードからビルドしたい場合は以下を実行します。

```shell
git clone https://github.com/shunsock/lazynix.git && cd lazynix
nix build # result/bin/lnix が成果物です
```

## 使い方

### プロジェクトを初期化する

はじめに、LazyNixのプロジェクトを作成します:

```shell
lnix init
```

このコマンドは2つのファイルを生成します:

- 📝 `lazynix.yaml` - 開発シェルの設定
- ⚙️ `flake.nix` - 開発シェルの設定をコンパイルした成果物 (LazyNixを使う場合は編集してはいけません)

Gitリポジトリ内で使う場合は、 `git add` をしておきましょう。

```shell
git add lazynix.yaml flake.nix
```

### lazynix.yaml を編集する

はじめて使う人はこちらをご覧ください。

- [始めの一歩](example/getting-started/lazynix.yaml): 一番スタンダードな設定でPythonの開発環境を作る例です。

実務で使う場合は、次の3つも確認すると良いでしょう。

- [パッケージのバージョンを完全に固定する](example/pinned/lazynix.yaml): 開発シェルに入れるパッケージのバージョンを固定できます。
- [ランタイムをDockerに変更する](example/docker/lazynix.yaml): DevShellのランタイムとしてDockerを選択できます。
- [コーディングエージェントを安全に動かす](example/coding_agent/README.jp.md): Claude CodeやCodex CLIをDockerで隔離し、秘密情報を隠す例です。


### 開発シェルを起動する

いよいよ開発シェルの起動です。次のコマンドを実行してください。

```bash
lnix develop
```

このとき、LazyNixは次の一連の作業をします:

1. `lazynix.yaml` を読む
2. `lazynix.yaml` に対応する `flake.nix` を生成
3. `--update` フラグが指定されているなら `flake.lock` を更新
4. 開発シェルを起動

手順3は地味に重要な部分です。`--update` フラグは依存関係のロックファイルを更新します。このフラグはデフォルトではオフなので、更新するときは明示的に指定してください。(`lnix update` を使うと、開発シェルに入らずにロックファイルを更新できます。)

開発シェルに入らずにhelloを起動してみましょう。`hello` は `lnix init` が生成する `lazynix.yaml` に最初から入っています。

```bash
lnix run -- hello
```

## LazyNixの他の機能を確認する

すべてのexampleとコマンドの一覧は、[exampleのREADME](example/README.jp.md)にあります。

LazyNixの機能をフルに使いたい方はこちらもご覧ください。

- [タスクランナーやテストの実行](example/task-and-test/lazynix.yaml): タスクランナーやテストの機能があります。
- [環境変数を設定する](example/env/README.jp.md): dotenvファイルを読み込んだり、YAMLに変数を書いたりする例です。
- [シェルのエイリアスを変更する](example/change_alias/lazynix.yaml): Shell内での開発をカスタマイズしたい場合に有効です。
- [direnvを組み合わせる](example/direnv/README.jp.md): direnvと組み合わせる例です。
- [CIでビルド可能であることを確認する](example/ci/README.jp.md): `flake.nix` の再生成忘れや壊れた開発シェルをCIで検知する例です。
- [Nixのchannelをオーバーライドする](example/override/README.jp.md): パッケージの取得元となるnixpkgsのchannelを差し替える例です。

## LazyNixで物足りなくなったら?

LazyNixを使っている場合、手元に `flake.nix`, `flake.lock` が生成されているはずです。これらのファイルはそのままNixの設定として利用できます。

1. ⚙️ 心配なら `lnix generate` を実行して `flake.nix` を再生成しておきましょう。
2. 🗑️ `lazynix.yaml` を削除します。

ここまで来れば貴方は立派なNixユーザーです!!

## 貢献

貢献を歓迎します!! (言語不問)

## ライセンス

[MIT License](./LICENSE)
