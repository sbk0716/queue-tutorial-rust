# タスクシステムの完成

**目的**: API と Worker を統合し、E2E 動作を確認する
**対象**: システム全体の動作を理解したい開発者

---

> 📍 **Step 1 / 3**: Queue + PostgreSQL（基礎）
>
> 本Chapterは、シンプルなキューシステムを構築する Step 1 の一部です。
> Step 1 で構築するシステム: `API → PostgreSQL → Queue → Worker → PostgreSQL 更新`

---

## システム構成（Step 1）

本章では、これまで実装してきたコンポーネントがどのように連携するかを確認します。以下の図は、タスク作成から処理完了までの E2E（End-to-End）フローを示しています。Client が POST リクエストを送ると、API はタスクを DB に保存してキューにメッセージを投入し、即座に 201 Created を返します。Worker はポーリングでメッセージを取得し、ステータスを `processing` → `completed` と更新します。最終的に Client は GET リクエストで `completed` 状態のタスクを確認できます。

```mermaid
sequenceDiagram
    autonumber
    participant C as Client
    participant A as Axum Router
    participant H as CreateTaskHandler
    participant DB as PostgreSQL
    participant Q as Queue
    participant W as Worker
    participant U as UpdateTaskStatusHandler

    C->>A: POST /tasks
    activate A
    A->>H: handle(request)
    activate H
    H->>DB: INSERT task (pending)
    DB-->>H: OK
    H->>Q: send TaskCreated
    Q-->>H: OK
    H-->>A: TaskDto
    deactivate H
    A-->>C: 201 Created
    deactivate A

    Note over Q,W: ポーリング

    W->>Q: receive
    activate W
    Q-->>W: TaskCreated
    W->>U: handle(processing)
    U->>DB: UPDATE status=processing
    DB-->>U: OK
    W->>W: Execute task
    W->>U: handle(completed)
    U->>DB: UPDATE status=completed
    DB-->>U: OK
    W->>Q: delete
    deactivate W

    C->>A: GET /tasks/{id}
    A->>DB: SELECT task
    DB-->>A: task
    A-->>C: status=completed
```

### コンポーネント一覧

| コンポーネント | クレート | 役割                           |
| -------------- | -------- | ------------------------------ |
| API Server     | `api`    | REST API エンドポイント        |
| Worker         | `worker` | キューのポーリング、タスク処理 |
| PostgreSQL     | -        | タスクメタデータ保存           |
| Queue          | -        | 非同期メッセージング           |

---

## E2E 動作確認

### 1. システム起動

```bash
# コンテナ起動
make up

# マイグレーション
make migrate

# コンテナ状態確認
docker compose ps
# NAME               STATUS
# tutorial-postgres  Up (healthy)
# localstack        Up (healthy)
```

### 2. API と Worker 起動

```bash
# ターミナル1: API
cargo run -p api

# ターミナル2: Worker
cargo run -p worker
```

### 3. タスク作成と確認

```bash
# タスク作成
TASK_ID=$(curl -s -X POST http://localhost:8000/tasks \
  -H "Content-Type: application/json" \
  -d '{"title": "Test Task", "description": "E2E test"}' \
  | jq -r '.id')

echo "Created task: $TASK_ID"

# 少し待ってステータス確認
sleep 2

curl http://localhost:8000/tasks/$TASK_ID | jq
```

### 期待されるレスポンス

```json
{
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "title": "Test Task",
  "description": "E2E test",
  "status": "completed",
  "retry_count": 0,
  "created_at": "2026-01-31T12:00:00Z",
  "updated_at": "2026-01-31T12:00:01Z"
}
```

---

## デモスクリプト

本書では、E2E 動作確認用のスクリプトを用意しています。

```bash
make demo
# または
./scripts/demo.sh
```

### デモスクリプトの内容

| ステップ | テスト                             | 内容                                     |
| -------- | ---------------------------------- | ---------------------------------------- |
| 1        | API ヘルスチェック                 | `/health` エンドポイントの確認           |
| 2        | タスク作成                         | タスク作成と ID 取得                     |
| 3        | タスク一覧取得                     | 一覧 API の確認                          |
| 4        | 個別タスク取得                     | 作成したタスクの取得                     |
| 5        | ステータス更新                     | 手動でのステータス遷移                   |
| 6        | タスク削除                         | タスクの削除と 404 確認                  |
| 7        | Worker ヘルスチェック              | Worker の `/health` 確認                 |
| 8        | タスク処理フロー確認               | Worker 処理で completed になることを確認 |
| 9        | ファイルアップロード               | Chapter 9 で実装                         |
| 10       | ファイル一覧取得                   | ファイル一覧の確認                       |
| 11       | ファイル取得                       | 個別ファイルの取得                       |
| 12       | ファイル処理フロー確認             | Worker 処理で processed になることを確認 |
| 13       | トランザクション・ロールバック検証 | 無効な遷移の拒否と 404 確認              |

### 期待される出力

```
========================================
  Rust Queue Tutorial - 動作確認デモ
========================================

[前提条件チェック]
✓ curl, jq がインストール済み

[1] API ヘルスチェック
→ GET http://localhost:8000/health
✓ API Server is healthy

[2] タスク作成
→ POST http://localhost:8000/tasks
✓ タスク作成成功: 550e8400-e29b-41d4-a716-446655440000

...（中略）...

[13] トランザクション・ロールバック検証
→ テスト1: 無効なステータス遷移（completed → processing）
✓ 無効な遷移が拒否された (HTTP 422)
✓ ロールバック確認: ステータスは completed のまま
→ テスト2: 存在しないリソースの削除
✓ 存在しないリソース削除: HTTP 404

========================================
  動作確認完了！
========================================
```

### デモスクリプトのコード例

`scripts/demo.sh` から主要な部分を抜粋します：

#### タスク作成

```bash
# タスク作成
TASK=$(curl -s -X POST "$API_URL/tasks" \
    -H "Content-Type: application/json" \
    -d '{"title": "Demo Task", "description": "This is a demo task"}')

TASK_ID=$(echo "$TASK" | jq -r '.id')
echo "タスク作成成功: $TASK_ID"
echo "$TASK" | jq .
```

#### Worker処理フロー確認

```bash
# タスク作成 → Worker処理 → completed確認
NEW_TASK=$(curl -s -X POST "$API_URL/tasks" \
    -H "Content-Type: application/json" \
    -d '{"title": "Worker Test Task"}')
NEW_TASK_ID=$(echo "$NEW_TASK" | jq -r '.id')

# Workerの処理を待機（最大10秒）
for i in {1..10}; do
    sleep 1
    STATUS=$(curl -s "$API_URL/tasks/$NEW_TASK_ID" | jq -r '.status')
    if [ "$STATUS" = "completed" ]; then
        echo "タスク処理完了: status = completed"
        break
    fi
done
```

---

## E2E テスト

API の統合テストは `crates/api/tests/api_integration.rs` に実装されています。

### テストクライアント

```rust
// reqwest: Rust の非同期 HTTP クライアントライブラリ
// API テストで HTTP リクエストを送信するために使用
use reqwest::Client;
// serde_json: JSON のシリアライズ/デシリアライズ
// Value: 任意の JSON 値を表す型
// json!: JSON オブジェクトを簡潔に記述するマクロ
use serde_json::{Value, json};

/// テスト用HTTPクライアント
/// API エンドポイントへのリクエストを簡潔に記述するためのラッパー
struct TestClient {
    // client: reqwest の HTTP クライアント
    // 内部でコネクションプールを管理し、効率的にリクエストを送信
    client: Client,
    // base_url: API サーバーのベース URL（例: "http://localhost:8000"）
    base_url: String,
}

impl TestClient {
    // fn new: コンストラクタ
    // base_url を受け取ってクライアントを初期化
    fn new(base_url: &str) -> Self {
        Self {
            // Client::new(): デフォルト設定で HTTP クライアントを作成
            client: Client::new(),
            // to_string(): &str → String に変換（所有権を持つ文字列）
            base_url: base_url.to_string(),
        }
    }

    // async fn get: GET リクエストを送信
    // &self: 不変参照（クライアントの状態を変更しない）
    // path: リクエスト先のパス（例: "/health", "/tasks"）
    // 戻り値: reqwest::Result<Response>（成功時はレスポンス、失敗時はエラー）
    async fn get(&self, path: &str) -> reqwest::Result<reqwest::Response> {
        self.client
            // format!: 文字列フォーマット（base_url + path を結合）
            .get(format!("{}{}", self.base_url, path))
            // send(): リクエストを非同期で送信
            .send()
            // .await: 非同期処理の完了を待つ
            .await
    }

    // async fn post: POST リクエストを送信
    // body: リクエストボディ（JSON 形式）
    async fn post(&self, path: &str, body: &Value) -> reqwest::Result<reqwest::Response> {
        self.client
            .post(format!("{}{}", self.base_url, path))
            // .json(body): Content-Type: application/json を設定し、
            // body を JSON 文字列にシリアライズ
            .json(body)
            .send()
            .await
    }
}
```

### ヘルスチェックテスト

```rust
// #[tokio::test]: Tokio ランタイムで非同期テストを実行するマクロ
// 通常の #[test] は同期関数のみ対応、非同期関数には #[tokio::test] が必要
#[tokio::test]
async fn test_health_endpoint() {
    // テストクライアントを初期化（API サーバーが起動している必要あり）
    let client = TestClient::new("http://localhost:8000");

    // ===== GET /health を実行 =====
    // .await: 非同期処理の完了を待つ
    // .expect(): 失敗時にパニック（テスト失敗）
    let response = client.get("/health").await.expect("Failed to get /health");
    // assert_eq!: 2つの値が等しいことを検証
    // response.status(): HTTP ステータスコードを取得
    assert_eq!(response.status(), 200);

    // ===== レスポンスボディを JSON としてパース =====
    // response.json(): レスポンスボディを指定した型にデシリアライズ
    // Value: 任意の JSON 値を表す型（構造が不明な場合に使用）
    let body: Value = response.json().await.expect("Failed to parse JSON");
    // body["status"]: JSON オブジェクトのフィールドにアクセス
    assert_eq!(body["status"], "healthy");
    assert_eq!(body["service"], "api");
}
```

### タスク作成テスト

```rust
// #[tokio::test]: 非同期テストを実行するマクロ
#[tokio::test]
async fn test_create_task() {
    // テストクライアントを初期化
    let client = TestClient::new("http://localhost:8000");

    // ===== POST /tasks でタスクを作成 =====
    let response = client
        .post(
            "/tasks",
            // json!マクロ: JSON オブジェクトを簡潔に記述
            // 内部で serde_json::Value に変換される
            &json!({
                "title": "Test Task",
                "description": "This is a test task"
            }),
        )
        .await
        // expect(): 失敗時にパニック（テスト失敗）
        .expect("Failed to create task");

    // ===== ステータスコードを検証 =====
    // 201 Created: リソース作成成功を示す HTTP ステータスコード
    assert_eq!(response.status(), 201);

    // ===== レスポンスボディを検証 =====
    let body: Value = response.json().await.expect("Failed to parse JSON");
    // is_string(): 値が文字列かどうかを確認
    // UUID 形式のタスク ID が返されることを検証
    assert!(body["id"].is_string());
    // タイトルがリクエストと一致することを検証
    assert_eq!(body["title"], "Test Task");
    // 新規作成時のステータスは "pending"
    assert_eq!(body["status"], "pending");
}
```

### テスト実行方法

```bash
# 前提条件
docker compose up -d
make migrate
cargo run -p api  # 別ターミナル

# テスト実行
cargo test -p api --test api_integration -- --test-threads=1
```

---

## 連続実行テスト

複数タスクを投入して並行処理を確認します。

```bash
# 5つのタスクを同時に投入
for i in {1..5}; do
  curl -s -X POST http://localhost:8000/tasks \
    -H "Content-Type: application/json" \
    -d "{\"title\": \"Task $i\", \"description\": \"Batch test\"}" &
done
wait

# 少し待って一覧確認
sleep 3
curl http://localhost:8000/tasks | jq '.items[] | {title, status}'
```

### 期待される出力

```json
{"title": "Task 1", "status": "completed"}
{"title": "Task 2", "status": "completed"}
{"title": "Task 3", "status": "completed"}
{"title": "Task 4", "status": "completed"}
{"title": "Task 5", "status": "completed"}
```

---

## ステータス遷移の確認

### 正常フロー

タスクが正常に処理される場合、ステータスは `pending` → `processing` → `completed` と遷移します。以下の図は、Worker がメッセージを受信してから処理を完了するまでの流れを示しています。各遷移はドメインルールによって厳密に管理されており、不正な遷移は DomainError として拒否されます。

```mermaid
stateDiagram-v2
    [*] --> pending: POST /tasks
    pending --> processing: Worker receives
    processing --> completed: Process success
    completed --> [*]
```

### 失敗フロー

処理中にエラーが発生した場合、Worker はメッセージを削除せずに処理を終了します。以下の図は、Visibility Timeout 経過後にメッセージが再キューされ、リトライされる流れを示しています。最大リトライ回数を超えた場合は `failed` に遷移し、メッセージは DLQ に移動されます。`failed` 状態のタスクは運用チームが原因を調査し、手動で対応する必要があります。

```mermaid
stateDiagram-v2
    [*] --> pending: POST /tasks
    pending --> processing: Worker receives
    processing --> failed: Process error
    processing --> processing: Retry (Visibility Timeout)
    failed --> [*]
```

### DB でのステータス確認

```bash
# PostgreSQL に直接接続して確認
# 注意: テーブルは app スキーマにあるため app.tasks を指定
docker exec -it tutorial-postgres psql -U tutorial -d queue_tutorial \
  -c "SELECT id, title, status, retry_count, updated_at FROM app.tasks ORDER BY created_at DESC LIMIT 5;"
```

---

## トラブルシューティング

### メッセージが処理されない

```bash
# 1. Worker が起動しているか確認
ps aux | grep "cargo run -p worker"

# 2. Worker ログでエラー確認
# Worker ターミナルでログを確認

# 3. キューにメッセージがあるか確認（LocalStack 4.0 サブドメイン形式）
aws --endpoint-url=http://localhost:4566 sqs receive-message \
  --queue-url http://sqs.ap-northeast-1.localhost.localstack.cloud:4566/000000000000/task-queue
```

### ステータスが更新されない

```bash
# 1. タスクIDが正しいか確認
curl http://localhost:8000/tasks | jq

# 2. DB で直接確認
docker exec -it tutorial-postgres psql -U tutorial -d queue_tutorial \
  -c "SELECT * FROM app.tasks WHERE id = 'your-task-id';"
```

### 接続エラー

| 実行場所 | PostgreSQL     | LocalStack      | Azurite         |
| -------- | -------------- | --------------- | --------------- |
| ホスト   | localhost:5432 | localhost:4566  | localhost:10001 |
| Docker内 | postgres:5432  | localstack:4566 | azurite:10001   |

---

## 現在の制限と次ステップ

Step 1 のシステムでは、基本的なタスク処理が完成しました。

| 機能                   | 状態     | 解決章                                     |
| ---------------------- | -------- | ------------------------------------------ |
| タスク CRUD            | ✓ 完了   | -                                          |
| キュー連携             | ✓ 完了   | -                                          |
| ステータス更新         | ✓ 完了   | -                                          |
| ファイル処理           | 未実装   | Chapter 9: ストレージでファイル管理        |
| トランザクション管理   | 基本実装 | Chapter 10: 本番品質のトランザクション管理 |
| DLQ エラーハンドリング | 未実装   | Chapter 11: エラーハンドリングと DLQ       |

---

## まとめ

Step 1 完了:

- API → PostgreSQL → Queue → Worker の E2E 動作
- CQRS パターンによる読み書き分離
- 複数タスクの並行処理
- `make demo` による自動テスト

---

## 関連ドキュメント

### 外部リソース

- [Docker Compose 公式](https://docs.docker.com/compose/)
- [LocalStack 公式](https://docs.localstack.cloud/)
- [jq マニュアル](https://jqlang.github.io/jq/manual/)

---

## Step 1 完了: ここまでで作れたもの

おめでとうございます！Step 1 が完了しました。

### 構築したシステム

```
API → PostgreSQL → Queue → Worker → PostgreSQL 更新
```

### 習得したスキル

| 項目       | 内容                                   |
| ---------- | -------------------------------------- |
| API 構築   | Axum + CQRS パターン                   |
| キュー操作 | メッセージの送受信、Visibility Timeout |
| Worker     | ポーリング、指数バックオフ             |
| DB 操作    | sqlx による CRUD                       |

### 次のステップへの橋渡し

Step 1 で構築したシステムには以下の制限があります：

| 制限                 | 説明                                     |
| -------------------- | ---------------------------------------- |
| メタデータのみ       | タスクの情報のみ、ファイル実体は扱えない |
| メッセージサイズ上限 | SQS: 256KB、Azure Queue: 64KB            |
| 大容量データ非対応   | 画像や文書ファイルの処理ができない       |

Step 2 では **Storage（S3/Blob Storage）** を追加し、これらの制限を解消します：

```
Step 1: API → PostgreSQL → Queue → Worker
Step 2: API → Storage → PostgreSQL → Queue → Worker → Storage取得
```

---

**Part 3: 拡張編**

**Next →** Chapter 9: ストレージでファイル管理
