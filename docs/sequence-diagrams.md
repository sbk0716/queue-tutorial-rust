# シーケンス図

各APIエンドポイントの処理フローを示します。

## タスク作成 (POST /tasks)

クライアントからタスク作成リクエストを受け、DBトランザクション内で保存後、キューにメッセージを送信します。

```mermaid
sequenceDiagram
    autonumber
    participant Client
    participant Router as Axum Router
    participant Handler as CreateTaskHandler
    participant DB as PostgreSQL
    participant Queue as SQS/Azure Queue
    participant Worker

    Client->>Router: POST /tasks
    Router->>Handler: handle(request)

    rect rgba(0, 0, 0, 0.1)
        Note over Handler,DB: Transaction
        Handler->>DB: BEGIN
        DB-->>Handler: OK
        Handler->>DB: INSERT task (status=pending)
        DB-->>Handler: OK
        Handler->>DB: COMMIT
        DB-->>Handler: OK
    end

    Handler->>Queue: Send TaskCreated message
    Queue-->>Handler: OK
    Handler-->>Router: TaskDto
    Router-->>Client: 201 Created

    loop Polling
        Worker->>Queue: Receive messages
    end
    Queue-->>Worker: TaskCreated message

    rect rgba(0, 0, 0, 0.1)
        Note over Worker,DB: Transaction
        Worker->>DB: BEGIN
        DB-->>Worker: OK
        Worker->>DB: UPDATE status=processing
        DB-->>Worker: OK
        Worker->>DB: COMMIT
        DB-->>Worker: OK
    end

    Worker->>Worker: Process task

    rect rgba(0, 0, 0, 0.1)
        Note over Worker,DB: Transaction
        Worker->>DB: BEGIN
        DB-->>Worker: OK
        Worker->>DB: UPDATE status=completed
        DB-->>Worker: OK
        Worker->>DB: COMMIT
        DB-->>Worker: OK
    end

    Worker->>Queue: Delete message
```

## ファイルアップロード (POST /files)

ファイルアップロードは **DBトランザクション** と **補償トランザクション** を組み合わせて使用します。

### 処理順序と失敗時の対応

| ステップ | 操作                   | トランザクション | 失敗時の対応           |
| -------- | ---------------------- | ---------------- | ---------------------- |
| 1        | Storage にアップロード | 外               | 処理中断               |
| 2        | DB BEGIN               | 開始             | -                      |
| 3        | DB INSERT              | 内               | Storage から削除       |
| 4        | DB COMMIT              | 終了             | Storage から削除       |
| 5        | Queue にメッセージ送信 | 外               | ログ出力（手動復旧可） |

以下の図は、ファイルアップロードの処理フローと補償トランザクションを示しています。

```mermaid
sequenceDiagram
    autonumber
    participant Client
    participant Router as Axum Router
    participant Handler as CreateFileHandler
    participant Storage as S3/Blob
    participant DB as PostgreSQL
    participant Queue as SQS/Azure Queue
    participant Worker

    Client->>Router: POST /files (multipart)
    Router->>Handler: handle(request)

    Note over Handler,Storage: トランザクション外
    Handler->>Storage: Upload file
    Storage-->>Handler: OK

    rect rgba(0, 0, 0, 0.1)
        Note over Handler,DB: Transaction
        Handler->>DB: BEGIN
        DB-->>Handler: OK
        Handler->>DB: INSERT file metadata
        DB-->>Handler: OK
        Handler->>DB: COMMIT
        DB-->>Handler: OK
    end

    alt DB失敗時（補償トランザクション）
        Handler->>Storage: Delete file (rollback)
        Handler-->>Router: Error
        Router-->>Client: 500 Error
    end

    Note over Handler,Queue: トランザクション外
    Handler->>Queue: Send FileUploaded message
    alt Queue失敗時
        Note over Handler: ログ出力のみ（DBに記録済み）
    end

    Handler-->>Router: FileDto
    Router-->>Client: 201 Created

    loop Polling
        Worker->>Queue: Receive messages
    end
    Queue-->>Worker: FileUploaded message

    rect rgba(0, 0, 0, 0.1)
        Note over Worker,DB: Transaction
        Worker->>DB: BEGIN
        DB-->>Worker: OK
        Worker->>DB: UPDATE status=processing
        DB-->>Worker: OK
        Worker->>DB: COMMIT
        DB-->>Worker: OK
    end

    Worker->>Worker: Process file

    rect rgba(0, 0, 0, 0.1)
        Note over Worker,DB: Transaction
        Worker->>DB: BEGIN
        DB-->>Worker: OK
        Worker->>DB: UPDATE status=processed
        DB-->>Worker: OK
        Worker->>DB: COMMIT
        DB-->>Worker: OK
    end

    Worker->>Queue: Delete message
```

## タスク取得 (GET /tasks/{id})

読み取り専用操作のため、Reader DBを使用します。トランザクションは使用しません。

```mermaid
sequenceDiagram
    autonumber
    participant Client
    participant Router as Axum Router
    participant Handler as GetTaskHandler
    participant DB as PostgreSQL (Reader)

    Client->>Router: GET /tasks/{id}
    Router->>Handler: handle(id)
    Handler->>DB: SELECT task
    DB-->>Handler: Task data
    Handler-->>Router: TaskDto
    Router-->>Client: 200 OK (Task JSON)
```

## ステータス更新 (PUT /tasks/{id}/status)

同一トランザクション内で読み取りと更新を行い、一貫性を保証します。

| 現在のステータス | 許可される遷移先  |
| ---------------- | ----------------- |
| pending          | processing        |
| processing       | completed, failed |

以下の図は、ステータス更新時のトランザクション処理フローを示しています。

```mermaid
sequenceDiagram
    autonumber
    participant Client
    participant Router as Axum Router
    participant Handler as UpdateTaskStatusHandler
    participant DB as PostgreSQL (Writer)

    Client->>Router: PUT /tasks/{id}/status
    Router->>Handler: handle(request)

    rect rgba(0, 0, 0, 0.1)
        Note over Handler,DB: Transaction（読み取り→更新を原子的に実行）
        Handler->>DB: BEGIN
        DB-->>Handler: OK
        Handler->>DB: SELECT task (check current status)
        DB-->>Handler: Task data

        alt Invalid transition
            Handler->>DB: ROLLBACK
            DB-->>Handler: OK
            Handler-->>Router: Error
            Router-->>Client: 422 Unprocessable Entity
        else Valid transition
            Handler->>DB: UPDATE status
            DB-->>Handler: OK
            Handler->>DB: COMMIT
            DB-->>Handler: OK
            Handler-->>Router: TaskDto
            Router-->>Client: 200 OK (Updated Task)
        end
    end
```

## タスク削除 (DELETE /tasks/{id})

存在確認を行ってから削除することで、存在しないタスクに対して404を返します。

```mermaid
sequenceDiagram
    autonumber
    participant Client
    participant Router as Axum Router
    participant Handler as DeleteTaskHandler
    participant DB as PostgreSQL (Writer)

    Client->>Router: DELETE /tasks/{id}
    Router->>Handler: handle(id)

    rect rgba(0, 0, 0, 0.1)
        Note over Handler,DB: Transaction
        Handler->>DB: BEGIN
        DB-->>Handler: OK
        Handler->>DB: SELECT task (check existence)
        DB-->>Handler: Task data or null

        alt Not found
            Handler->>DB: ROLLBACK
            DB-->>Handler: OK
            Handler-->>Router: Error
            Router-->>Client: 404 Not Found
        else Found
            Handler->>DB: DELETE task
            DB-->>Handler: OK
            Handler->>DB: COMMIT
            DB-->>Handler: OK
            Handler-->>Router: Ok(())
            Router-->>Client: 204 No Content
        end
    end
```

## 指数バックオフ（Worker）

Workerは空のキューに対して指数バックオフ（ジッター付き）を適用し、
不要なポーリングを減らしてリソース消費を抑えます。

| パラメータ   | 値               |
| ------------ | ---------------- |
| 初期遅延     | 100ms            |
| 最大遅延     | 30秒             |
| リセット条件 | メッセージ受信時 |

以下の図は、指数バックオフのアルゴリズムを示しています。

```mermaid
flowchart LR
    A[Start: 100ms] -->|poll queue| B{Message?}
    B -->|Yes| C[Reset to 100ms]
    B -->|No| D[delay * 2]
    D -->|check| E{> 30s?}
    E -->|Yes| F[Cap at 30s]
    E -->|No| G[Use new delay]
    F -->|apply| H[Add jitter]
    G -->|apply| H
    H -->|wait| B
    C -->|process| B
```
