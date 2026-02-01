# 設定

## 設定ファイル

| ファイル                  | 用途                       | プロバイダー                     |
| ------------------------- | -------------------------- | -------------------------------- |
| `config/local.yaml`       | ローカル開発（デフォルト） | LocalStack（AWS エミュレーター） |
| `config/local-azure.yaml` | ローカル開発               | Azurite（Azure エミュレーター）  |
| `.env.example`            | 環境変数の参考例           | -                                |
| `.env`                    | 個人設定（git 無視）       | -                                |

## 設定の読み込み順序

設定は以下の順序で読み込まれ、後から読み込まれた値が優先されます。

1. **YAML ファイル** - `config/local.yaml`（または `CONFIG_PATH` で指定したファイル）
2. **環境変数** - `.env` ファイルまたはシェルで設定した `APP__xxx`

### .env ファイルの使い方

`.env` ファイルを使うと、YAML を変更せずに設定を上書きできます。

```bash
# .env.example を .env にコピー
cp .env.example .env

# .env を編集（この設定が YAML より優先される）
vim .env

# 実行
cargo run -p api
```

`.env` ファイルは `.gitignore` で無視されるため、機密情報を安全に管理できます。

### 設定ファイルの切り替え

```bash
# LocalStack（デフォルト）
cargo run -p api
# または
make run-api

# Azurite
CONFIG_PATH=config/local-azure.yaml cargo run -p api
# または
make run-api-azure
```

### 本番環境

本番環境では設定ファイルを使わず、環境変数のみで設定します。
機密情報は SSM Parameter Store や Secrets Manager で管理し、ECS/EKS タスク定義で環境変数として注入します。

```bash
# 本番起動例（ECS タスク定義などで設定）
APP__ENV=production \
APP__LOG_LEVEL=info \
APP__DATABASE__WRITER__URL=postgres://admin:xxx@writer.cluster.rds.amazonaws.com:5432/app \
APP__DATABASE__READER__URL=postgres://admin:xxx@reader.cluster.rds.amazonaws.com:5432/app \
APP__QUEUE__PROVIDER=aws \
APP__QUEUE__AWS__REGION=ap-northeast-1 \
APP__QUEUE__AWS__TASK_QUEUE_URL=https://sqs.ap-northeast-1.amazonaws.com/123456789012/task-queue \
APP__STORAGE__PROVIDER=aws \
APP__STORAGE__AWS__REGION=ap-northeast-1 \
APP__STORAGE__AWS__BUCKET_NAME=my-app-uploads \
./api
```

本番環境のポイント：
- `endpoint_url` を省略 → 実際の AWS/Azure エンドポイントを使用
- IAM Role / Managed Identity で認証（アクセスキー不要）
- Writer/Reader エンドポイントを分離（Aurora 等）
- 機密情報は環境変数経由で注入（設定ファイルに含めない）

## 環境変数オーバーライド

`APP__` プレフィックス、`__` 区切りで設定を上書きできます。

```bash
# データベースURL
export APP__DATABASE__WRITER__URL=postgres://user:pass@host:5432/db
export APP__DATABASE__READER__URL=postgres://user:pass@host:5432/db

# ログレベル
export APP__LOG_LEVEL=debug

# キュープロバイダー
export APP__QUEUE__PROVIDER=aws
```

## 設定項目一覧

### 基本設定

```yaml
env: local           # 環境名
log_level: debug     # trace, debug, info, warn, error
log_format: json     # json または pretty
```

### データベース設定

```yaml
database:
  writer:
    url: postgres://user:pass@host:5432/db
    max_connections: 5
    min_connections: 1
    acquire_timeout_secs: 30
    idle_timeout_secs: 600
    max_lifetime_secs: 1800
  reader:
    url: postgres://user:pass@host:5432/db
    max_connections: 10
    min_connections: 2
```

### キュー設定

#### AWS SQS

```yaml
queue:
  provider: aws
  aws:
    region: ap-northeast-1
    endpoint_url: http://localhost:4566  # LocalStack
    # LocalStack 4.0 ではサブドメイン形式のキューURLが必要
    task_queue_url: http://sqs.ap-northeast-1.localhost.localstack.cloud:4566/000000000000/task-queue
    file_queue_url: http://sqs.ap-northeast-1.localhost.localstack.cloud:4566/000000000000/file-queue
```

> **注意**: LocalStack 4.0 以降ではキューURLがサブドメイン形式に変更されました。
> `endpoint_url` だけでは動作しないため、明示的に `task_queue_url` と `file_queue_url` を指定してください。

#### Azure Queue Storage

```yaml
queue:
  provider: azure
  azure:
    connection_string: http://127.0.0.1:10001
    account_name: devstoreaccount1
    task_queue_name: task-queue
    file_queue_name: file-queue
```

### ストレージ設定

#### AWS S3

```yaml
storage:
  provider: aws
  aws:
    region: ap-northeast-1
    endpoint_url: http://localhost:4566
    bucket_name: uploads
```

#### Azure Blob Storage

```yaml
storage:
  provider: azure
  azure:
    connection_string: http://127.0.0.1:10000
    account_name: devstoreaccount1
    container_name: uploads
```

### API設定

```yaml
api:
  host: "0.0.0.0"
  port: 8000
  timeout_secs: 30
  body_limit_bytes: 10485760  # 10MB
```

### CORS設定

```yaml
api:
  cors:
    # 許可するオリジン（空の場合はすべて許可）
    allowed_origins:
      - "https://example.com"
      - "https://www.example.com"
    # 許可するHTTPメソッド（空の場合はすべて許可）
    allowed_methods:
      - "GET"
      - "POST"
      - "PUT"
      - "DELETE"
    # 許可するヘッダー（空の場合はすべて許可）
    allowed_headers:
      - "Content-Type"
      - "Authorization"
      - "X-Request-ID"
    # 認証情報（Cookie等）を許可するか
    allow_credentials: true
    # プリフライトリクエストのキャッシュ時間（秒）
    max_age_secs: 3600
```

**ローカル開発時**: CORS設定を省略するとすべてのオリジン・メソッド・ヘッダーが許可されます。

**本番環境**: 明示的にオリジンを制限することを推奨します。

### Worker設定

```yaml
worker:
  max_concurrent: 10          # 最大同時処理数
  max_retries: 3              # 最大リトライ回数
  visibility_timeout_secs: 300
  base_delay_ms: 100          # バックオフ初期値
  max_delay_ms: 30000         # バックオフ最大値
  batch_size: 10              # 一度に取得するメッセージ数
```

### ヘルスチェック設定

```yaml
health:
  port: 8001  # Workerのヘルスチェックポート
```

## プロバイダー切り替え

### LocalStack（デフォルト）

```bash
# 起動
docker compose up -d
make migrate

# 実行
cargo run -p api
cargo run -p worker
```

### Azurite

```bash
# 起動
docker compose --profile azure up -d
make migrate

# 実行
CONFIG_PATH=config/local-azure.yaml cargo run -p api
CONFIG_PATH=config/local-azure.yaml cargo run -p worker

# または Makefile 経由
make run-api-azure
make run-worker-azure
```

## ローカル開発の接続情報

### PostgreSQL

- Host: `localhost:5432`
- Database: `queue_tutorial`
- User: `tutorial`
- Password: `tutorial`

### LocalStack

- Endpoint: `http://localhost:4566`
- Region: `ap-northeast-1`

### Azurite

- Queue: `http://localhost:10001`
- Blob: `http://localhost:10000`
- Account: `devstoreaccount1`
- Key: `Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==`
