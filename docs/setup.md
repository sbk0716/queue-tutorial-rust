# セットアップ

## 前提条件

- Rust 1.85+
- Docker & Docker Compose
- make
- jq（動作確認スクリプト用）

## LocalStack（AWS エミュレータ）

### 起動

```bash
# PostgreSQL + LocalStack を起動
docker compose up -d
```

**自動初期化**: LocalStack起動時に以下が自動作成されます（init hooks機能）:
- SQSキュー: `task-queue`, `task-queue-dlq`, `file-queue`, `file-queue-dlq`
- S3バケット: `uploads`

初期化スクリプト: `scripts/localstack/init-aws.sh`

## Azurite（Azure エミュレータ）

### 起動

```bash
# PostgreSQL + LocalStack + Azurite を起動
docker compose --profile azure up -d
```

`--profile azure` を指定することで、Azurite関連サービスも起動されます。

**自動初期化**: `azurite-init`コンテナが以下を自動作成:
- キュー: `task-queue`, `task-queue-dlq`, `file-queue`, `file-queue-dlq`
- Blobコンテナ: `uploads`

初期化スクリプト: `scripts/azurite/init-azure.sh`

### 再初期化（必要な場合）

```bash
# コンテナを再作成すると初期化スクリプトが再実行される
docker compose down && docker compose up -d
```

### Docker Compose profiles について

```yaml
# compose.yaml
azurite:
  profiles:
    - azure  # --profile azure 指定時のみ起動
```

| コマンド                               | 起動サービス                                |
| -------------------------------------- | ------------------------------------------- |
| `docker compose up -d`                 | postgres, localstack                        |
| `docker compose --profile azure up -d` | postgres, localstack, azurite, azurite-init |

## マイグレーション

```bash
make migrate
```

## APIとWorkerの起動

### LocalStack使用時

```bash
# ターミナル1: API
cargo run -p api

# ターミナル2: Worker
cargo run -p worker
```

### Azurite使用時

```bash
# ターミナル1: API
CONFIG_PATH=config/local-azure.yaml cargo run -p api

# ターミナル2: Worker
CONFIG_PATH=config/local-azure.yaml cargo run -p worker
```

## 動作確認

```bash
make demo
# または
./scripts/demo.sh
```

実行内容:
1. APIヘルスチェック
2. タスクCRUD操作
3. Workerによるタスク処理確認
4. ファイルアップロード
5. Workerによるファイル処理確認

## クリーンアップ

```bash
# コンテナ停止・ボリューム削除・ビルド成果物削除
make clean
```

## トラブルシューティング

### LocalStackのキューが作成されていない

```bash
# コンテナを再作成（初期化スクリプトが再実行される）
docker compose down -v
docker compose up -d
```

### Azuriteに接続できない

```bash
# healthcheck確認
docker compose ps

# コンテナを再作成
docker compose --profile azure down -v
docker compose --profile azure up -d
```

### マイグレーションが失敗する

```bash
# PostgreSQLが起動しているか確認
docker compose ps postgres

# 接続確認
psql postgres://tutorial:tutorial@localhost:5432/queue_tutorial
```
