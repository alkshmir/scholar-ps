# scholar-ps

スカラネット・パーソナル（https://scholar-ps.sas.jasso.go.jp/mypage/top_open.do）に同期ブロッキング HTTP（`ureq`）でログインし、詳細情報タブの「返還情報」を日本語 JSON（`円`・`回` などの単位除去済み）で取得する Rust プロジェクトです。

## Workspace 構成

- `crates/scraper` (`scholar-ps-scraper`): スクレイピング・HTML パースの共通ライブラリ
- `crates/cli` (`scholar-ps-cli`): 返還情報を取得して標準出力に日本語 JSON を表示する CLI
- `crates/server` (`scholar-ps-server`): `tiny_http` による同期ブロッキング HTTP サーバー

## 環境変数

```
SCHOLAR_PS_USER=<username>
SCHOLAR_PS_PASSWORD=<login password>
SCHOLAR_PS_NUMBER=<scholarship number>
```

HTTP サーバー用の任意環境変数:

- `PORT`: 待受ポート（デフォルト: `8080`）
- `LISTEN_ADDR`: 待受アドレス（設定時は `PORT` より優先、例: `127.0.0.1:8080`）

## ビルド・実行

CLI と HTTP サーバーは別々にビルドできます。

```bash
# CLI のみビルド・実行
cargo build --release -p scholar-ps-cli
./target/release/scholar-ps-cli

# HTTP サーバーのみビルド・実行
cargo build --release -p scholar-ps-server
./target/release/scholar-ps-server
```

HTTP サーバーのエンドポイント（リクエストパラメータなし）:

- `GET /`: 詳細情報タブの「返還情報」を日本語 JSON で返却
- `GET /healthz`: ヘルスチェック（`{"status":"ok"}`）

## Docker

```bash
# HTTP サーバー用イメージ（デフォルトターゲット）
docker build -t scholar-ps-server .
docker run --rm -p 8080:8080 --env-file .env scholar-ps-server

# CLI 用イメージ
docker build --target cli -t scholar-ps-cli .
docker run --rm --env-file .env scholar-ps-cli
```

## GitHub Actions

- `.github/workflows/ci.yml` (`on: pull_request`): `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`
- `.github/workflows/build.yml` (`on: push` to `main`, `on: release`): `linux/amd64` / `linux/arm64` 両対応の Docker イメージ（`server` / `cli`）およびバイナリアーカイブのビルド
