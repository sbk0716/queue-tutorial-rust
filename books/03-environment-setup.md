# 環境構築

**目的**: Docker Compose で開発環境を構築し、LocalStack/Azurite との接続を確認する
**対象**: Docker と Rust の基本操作ができる開発者

---

> 📍 **Step 1 / 3**: Queue + PostgreSQL（基礎）
>
> 本Chapterは、シンプルなキューシステムを構築する Step 1 の一部です。
> Step 1 で構築するシステム: `API → PostgreSQL → Queue → Worker → PostgreSQL 更新`

---

## 前提条件

| ツール         | バージョン | 確認コマンド             | 用途                 |
| -------------- | ---------- | ------------------------ | -------------------- |
| Rust           | 1.85+      | `rustc --version`        | アプリケーション開発 |
| Docker         | 20.10+     | `docker --version`       | コンテナ実行         |
| Docker Compose | 2.0+       | `docker compose version` | 複数コンテナ管理     |
| sqlx-cli       | 0.8+       | `sqlx --version`         | マイグレーション     |
| jq             | -          | `jq --version`           | 動作確認スクリプト   |

### sqlx-cli のインストール

```bash
cargo install sqlx-cli --no-default-features --features postgres
```

---

## プロジェクト構成

最終的なプロジェクト構成は以下のようになります。

```
queue-tutorial-rust/
├── Cargo.toml              # Workspace 設定
├── compose.yaml            # Docker Compose
├── Makefile                # 開発コマンド
├── config/
│   ├── local.yaml          # LocalStack 設定（デフォルト）
│   └── local-azure.yaml    # Azurite 設定
├── migrations/             # SQL マイグレーション
├── scripts/
│   ├── localstack/         # LocalStack 初期化（自動実行）
│   ├── azurite/            # Azurite 初期化（自動実行）
│   └── demo.sh             # 動作確認スクリプト
└── crates/
    ├── shared/             # 設定、ユーティリティ
    ├── domain/             # エンティティ、値オブジェクト
    ├── application/        # CQRS ハンドラー
    ├── infrastructure/     # DB、Queue、Storage 実装
    ├── api/                # Axum HTTP サーバー
    └── worker/             # Queue ポーリング
```

---

## Docker Compose 設定

### コンテナ構成

ローカル開発環境では、Docker Compose を使用して PostgreSQL とクラウドエミュレーターを起動します。以下の図は、ホストマシン上で動作する API Server と Worker が、Docker ネットワーク内のコンテナ群とどのように通信するかを示しています。LocalStack は AWS SQS/S3 を、Azurite は Azure Queue Storage/Blob Storage をエミュレートします。開発者はクラウドサービスを使わずに、本番と同等の環境でアプリケーションを開発・テストできます。

```mermaid
flowchart LR
    subgraph Network["tutorial-network"]
        PG[(PostgreSQL :5432)]
        LS[LocalStack :4566]
        AZ[Azurite :10000-10002]
    end

    subgraph Host["ホストマシン"]
        API[API Server :8000]
        Worker[Worker :8001]
    end

    API -->|query/write| PG
    API -->|SQS/S3| LS
    Worker -->|update| PG
    Worker -->|SQS/S3| LS
    API -.->|Queue/Blob| AZ
    Worker -.->|Queue/Blob| AZ
```

> **注**: Azurite は `--profile azure` オプション指定時のみ起動します。

### 主要設定

| コンテナ   | イメージ                                       | ポート      | 役割                 |
| ---------- | ---------------------------------------------- | ----------- | -------------------- |
| postgres   | postgres:17-alpine                             | 5432        | データベース         |
| localstack | localstack/localstack:4.0                      | 4566        | AWS エミュレーター   |
| azurite    | mcr.microsoft.com/azure-storage/azurite:3.35.0 | 10000-10002 | Azure エミュレーター |

### 完全な compose.yaml

```yaml
# Docker Compose for Queue Tutorial Rust
# ローカル開発環境

services:
  # ============================================
  # PostgreSQL（ローカルではWriter/Reader同一）
  # ============================================
  postgres:
    image: postgres:17-alpine
    container_name: tutorial-postgres
    ports:
      - "5432:5432"
    environment:
      POSTGRES_USER: tutorial
      POSTGRES_PASSWORD: tutorial
      POSTGRES_DB: queue_tutorial
    volumes:
      - postgres_data:/var/lib/postgresql/data
    networks:
      - tutorial-network
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U tutorial -d queue_tutorial"]
      interval: 5s
      timeout: 5s
      retries: 5

  # ============================================
  # LocalStack（AWS SQS, S3エミュレーション）
  # ============================================
  localstack:
    image: localstack/localstack:4.0
    container_name: localstack
    ports:
      - "4566:4566"
      - "4510-4559:4510-4559"
    environment:
      - SERVICES=sqs,s3
      - DEBUG=0
      - AWS_DEFAULT_REGION=ap-northeast-1
      - PERSISTENCE=1
    volumes:
      - localstack_data:/var/lib/localstack
      - /var/run/docker.sock:/var/run/docker.sock
      - ./scripts/localstack:/etc/localstack/init/ready.d
    networks:
      - tutorial-network
    healthcheck:
      test: ["CMD", "curl", "-f", "http://localhost:4566/_localstack/health"]
      interval: 10s
      timeout: 5s
      retries: 3

  # ============================================
  # Azurite（Azure Storage Emulator）- オプション
  # ============================================
  azurite:
    image: mcr.microsoft.com/azure-storage/azurite:3.35.0
    container_name: azurite
    ports:
      - "10000:10000"  # Blob
      - "10001:10001"  # Queue
      - "10002:10002"  # Table
    command: >
      azurite
      --blobHost 0.0.0.0
      --queueHost 0.0.0.0
      --tableHost 0.0.0.0
      --loose
      --disableTelemetry
      --skipApiVersionCheck
    volumes:
      - azurite_data:/data
    networks:
      - tutorial-network
    profiles:
      - azure  # --profile azure で起動
    healthcheck:
      test: ["CMD-SHELL", "node -e \"require('http').get('http://localhost:10001', (r) => process.exit(r.statusCode === 400 ? 0 : 1)).on('error', () => process.exit(1))\""]
      interval: 5s
      timeout: 3s
      retries: 10

  # Azurite初期化コンテナ
  azurite-init:
    image: mcr.microsoft.com/azure-cli:2.67.0
    container_name: azurite-init
    depends_on:
      azurite:
        condition: service_healthy
    volumes:
      - ./scripts/azurite:/scripts:ro
    entrypoint: ["/bin/bash", "/scripts/init-azure.sh"]
    networks:
      - tutorial-network
    profiles:
      - azure

networks:
  tutorial-network:
    driver: bridge

volumes:
  postgres_data:
  localstack_data:
  azurite_data:
```

### 設計のポイント

| 項目                | 設定               | 理由                             |
| ------------------- | ------------------ | -------------------------------- |
| `profiles: [azure]` | Azurite オプション | デフォルトは LocalStack のみ     |
| `healthcheck`       | 全コンテナに設定   | 依存関係の確実な起動順序         |
| `init/ready.d`      | LocalStack         | 起動時にキュー・バケット自動作成 |
| Volume マウント     | データ永続化       | 再起動してもデータ保持           |

---

## 自動初期化

### LocalStack（AWS 互換）

LocalStack 起動時、`scripts/localstack/init-aws.sh` が自動実行され、以下が作成されます：

| リソース    | 名前           | 用途           |
| ----------- | -------------- | -------------- |
| SQS キュー  | task-queue     | タスク処理用   |
| SQS キュー  | task-queue-dlq | タスク DLQ     |
| SQS キュー  | file-queue     | ファイル処理用 |
| SQS キュー  | file-queue-dlq | ファイル DLQ   |
| S3 バケット | uploads        | ファイル保存用 |

### Azurite（Azure 互換）

Azurite 起動後、`azurite-init` コンテナが `scripts/azurite/init-azure.sh` を実行し、以下が作成されます：

| リソース      | 名前           | 用途           |
| ------------- | -------------- | -------------- |
| Queue         | task-queue     | タスク処理用   |
| Queue         | task-queue-dlq | タスク DLQ     |
| Queue         | file-queue     | ファイル処理用 |
| Queue         | file-queue-dlq | ファイル DLQ   |
| Blob コンテナ | uploads        | ファイル保存用 |

---

## Makefile コマンド

開発効率化のためのコマンドを用意しています。

### Docker 操作

| コマンド        | 説明                        |
| --------------- | --------------------------- |
| `make up`       | LocalStack で起動           |
| `make up-azure` | LocalStack + Azurite で起動 |
| `make down`     | コンテナ停止                |
| `make logs`     | 全ログ表示                  |

### データベース

| コマンド           | 説明                     |
| ------------------ | ------------------------ |
| `make migrate`     | マイグレーション実行     |
| `make migrate-add` | 新規マイグレーション作成 |

### 開発

| コマンド             | 説明                   |
| -------------------- | ---------------------- |
| `make dev-build`     | 開発ビルド             |
| `make release-build` | リリースビルド         |
| `make test`          | テスト実行             |
| `make fmt`           | コードフォーマット     |
| `make lint`          | Clippy による静的解析  |
| `make demo`          | 動作確認スクリプト実行 |

### クリーンアップ

| コマンド     | 説明                                           |
| ------------ | ---------------------------------------------- |
| `make clean` | コンテナ停止・ボリューム削除・ビルド成果物削除 |

---

## クイックスタートと起動確認

```bash
# 1. コンテナ起動
make up

# 2. マイグレーション
make migrate

# 3. API サーバー起動（ターミナル1）
cargo run -p api

# 4. Worker 起動（ターミナル2）
cargo run -p worker

# 5. 動作確認
make demo
```

### 起動確認

```bash
# コンテナ状態確認
docker compose ps

# 期待される出力:
# NAME                STATUS
# tutorial-postgres   Up (healthy)
# localstack         Up (healthy)

# API ヘルスチェック
curl http://localhost:8000/health

# 期待される出力:
# {"status":"healthy"}

# デモスクリプト実行
make demo

# 期待される出力:
# ======================================
# Queue Tutorial Demo
# ======================================
# [✓] API health check passed
# [✓] Task creation passed
# ...
# ======================================
# All 13 tests passed!
# ======================================
```

> **Azure を使用する場合**: 本 Chapter の末尾「オプション: マルチクラウド対応（Azurite）」セクションを参照してください。

---

## 設定ファイルの切り替え

環境変数 `CONFIG_PATH` で設定ファイルを切り替えます。

| 設定ファイル              | 用途                     | 起動コマンド                                           |
| ------------------------- | ------------------------ | ------------------------------------------------------ |
| `config/local.yaml`       | LocalStack（デフォルト） | `cargo run -p api`                                     |
| `config/local-azure.yaml` | Azurite                  | `CONFIG_PATH=config/local-azure.yaml cargo run -p api` |

> **本番環境**: 設定ファイルを使わず、環境変数のみで設定します。詳細は [docs/configuration.md](../docs/configuration.md) を参照。

### .env ファイルによる設定上書き

`.env` ファイルを使うと、YAML を変更せずに設定を上書きできます。

```bash
# .env.example を .env にコピー
cp .env.example .env

# .env を編集（この設定が YAML より優先される）
vim .env

# 実行（.env が自動的に読み込まれる）
cargo run -p api
```

`.env` ファイルは `.gitignore` で無視されるため、機密情報を安全に管理できます。

**設定の優先順位**:
1. `APP__xxx` 環境変数（.env またはシェルから）← 最優先
2. `config/*.yaml` ファイル

### 設定例（local.yaml）

```yaml
env: local
log_level: debug

database:
  writer:
    # search_path=app でスキーマを指定
    url: postgres://tutorial:tutorial@localhost:5432/queue_tutorial?options=-c%20search_path%3Dapp
  reader:
    url: postgres://tutorial:tutorial@localhost:5432/queue_tutorial?options=-c%20search_path%3Dapp

queue:
  provider: aws
  aws:
    region: ap-northeast-1
    endpoint_url: http://localhost:4566
    # LocalStack 4.0 ではサブドメイン形式のURLが必要
    task_queue_url: http://sqs.ap-northeast-1.localhost.localstack.cloud:4566/000000000000/task-queue
    file_queue_url: http://sqs.ap-northeast-1.localhost.localstack.cloud:4566/000000000000/file-queue

storage:
  provider: aws
  aws:
    region: ap-northeast-1
    endpoint_url: http://localhost:4566
    bucket_name: uploads
```

> **LocalStack 4.0 対応**: キューURLがサブドメイン形式に変更されました。`endpoint_url` だけでは動作しないため、`task_queue_url` と `file_queue_url` を明示的に指定してください。

---

## トラブルシューティング

### コンテナが起動しない

```bash
# ログを確認
docker compose logs postgres
docker compose logs localstack

# コンテナを再作成
docker compose down -v
docker compose up -d
```

### LocalStack のキューが作成されていない

```bash
# 初期化スクリプトのログを確認
docker compose logs localstack | grep -A 10 "init-aws"

# コンテナを再作成（初期化スクリプトが再実行される）
docker compose down -v
docker compose up -d
```

### マイグレーションが失敗する

```bash
# PostgreSQL が起動しているか確認
docker compose ps postgres

# 接続確認
psql postgres://tutorial:tutorial@localhost:5432/queue_tutorial

# psql がない場合は docker 経由で確認
docker exec -it tutorial-postgres psql -U tutorial -d queue_tutorial -c "SELECT 1"
```

### ポートが既に使用中

```bash
# 使用中のポートを確認
lsof -i :5432
lsof -i :4566
lsof -i :8000

# 既存プロセスを停止するか、compose.yaml でポートを変更
```

---

## 接続情報まとめ

### PostgreSQL

| 項目     | 値                                                                                          |
| -------- | ------------------------------------------------------------------------------------------- |
| Host     | localhost:5432                                                                              |
| Database | queue_tutorial                                                                              |
| Schema   | app                                                                                         |
| User     | tutorial                                                                                    |
| Password | tutorial                                                                                    |
| URL      | `postgres://tutorial:tutorial@localhost:5432/queue_tutorial?options=-c%20search_path%3Dapp` |

### LocalStack（AWS エミュレーター）

| 項目           | 値                                                                                  |
| -------------- | ----------------------------------------------------------------------------------- |
| Endpoint       | http://localhost:4566                                                               |
| Region         | ap-northeast-1                                                                      |
| Task Queue URL | `http://sqs.ap-northeast-1.localhost.localstack.cloud:4566/000000000000/task-queue` |
| File Queue URL | `http://sqs.ap-northeast-1.localhost.localstack.cloud:4566/000000000000/file-queue` |

> **LocalStack 4.0**: キューURLがサブドメイン形式に変更されました。

---

## オプション: マルチクラウド対応（Azurite）

本書では LocalStack（AWS 互換）をデフォルトとしていますが、Azure を使いたい場合は Azurite エミュレーターを使用できます。

### クイックスタート

```bash
# 1. コンテナ起動（azure プロファイル）
make up-azure

# 2. マイグレーション
make migrate

# 3. API サーバー起動（ターミナル1）
CONFIG_PATH=config/local-azure.yaml cargo run -p api

# 4. Worker 起動（ターミナル2）
CONFIG_PATH=config/local-azure.yaml cargo run -p worker

# 5. 動作確認
make demo
```

### 設定例（local-azure.yaml）

```yaml
env: local
log_level: debug

database:
  writer:
    url: postgres://tutorial:tutorial@localhost:5432/queue_tutorial?options=-c%20search_path%3Dapp
  reader:
    url: postgres://tutorial:tutorial@localhost:5432/queue_tutorial?options=-c%20search_path%3Dapp

queue:
  provider: azure
  azure:
    connection_string: http://127.0.0.1:10001
    account_name: devstoreaccount1
    task_queue_name: task-queue
    file_queue_name: file-queue

storage:
  provider: azure
  azure:
    connection_string: http://127.0.0.1:10000
    account_name: devstoreaccount1
    container_name: uploads
```

### 接続情報

| 項目           | 値                                                                                         |
| -------------- | ------------------------------------------------------------------------------------------ |
| Blob Endpoint  | http://localhost:10000                                                                     |
| Queue Endpoint | http://localhost:10001                                                                     |
| Account Name   | devstoreaccount1                                                                           |
| Account Key    | `Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==` |

### トラブルシューティング

```bash
# healthcheck 確認
docker compose --profile azure ps

# コンテナを再作成
docker compose --profile azure down -v
docker compose --profile azure up -d
```

---

## 関連ドキュメント

### 外部リソース

- [LocalStack](https://localstack.cloud/)
- [Azurite GitHub](https://github.com/Azure/Azurite)
- [Docker Compose 仕様](https://docs.docker.com/compose/compose-file/)
- [sqlx-cli](https://github.com/launchbadge/sqlx/tree/main/sqlx-cli)

---

**Next →** Chapter 4: キューの基礎
