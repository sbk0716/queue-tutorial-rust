# 本番品質のトランザクション管理

**目的**: 分散システムにおける補償トランザクションと失敗時の整合性保証を学ぶ
**対象**: 本番環境で運用するための品質強化を学びたい開発者

---

> 🚀 **Step 3 / 3 開始**: エラーハンドリングと本番品質
>
> Step 2 までで機能は揃いました。Step 3 では、
> 本番環境で運用するための品質強化を行います。
>
> - 補償トランザクション（失敗時のロールバック）
> - 分散システムの整合性
> - Dead Letter Queue（DLQ）
>
> **Step 3 で構築するシステム:**
> `API → Storage → PostgreSQL(Transaction) → Queue → Worker → DLQ`

---

## この Chapter で学ぶこと

| トピック             | 説明                         |
| -------------------- | ---------------------------- |
| 補償トランザクション | DB 失敗時の Storage 削除など |
| 分散システムの整合性 | 2PC を使わない整合性保証     |
| 失敗時の対応パターン | 各ステップでの失敗対応       |
| マイグレーション管理 | sqlx-cli による DB 管理      |

> **前提知識**: CQRS パターン、Generic Executor、基本的なトランザクション操作は
> 「Chapter 5: CQRS とデータベース基礎」で解説しています。まだ読んでいない場合は先に参照してください。

---

## なぜ補償トランザクションか

### 分散システムの課題

本システムでは、複数のサービスにまたがる操作があります：

```
Storage → PostgreSQL → Queue
```

従来の単一データベースシステムでは、トランザクションで原子性を保証できました。
しかし、分散システムでは 2 相コミット（2PC）は以下の理由で避けられます：

| 問題         | 説明                                 |
| ------------ | ------------------------------------ |
| 可用性の低下 | 参加者全員が利用可能である必要がある |
| レイテンシ   | 複数回のラウンドトリップが必要       |
| 複雑性       | コーディネーターの実装が複雑         |

### 補償トランザクションの考え方

代わりに「補償トランザクション」を使用します：

1. 各操作を順番に実行
2. 途中で失敗したら、完了済みの操作を「打ち消す」処理を実行

```mermaid
flowchart LR
    A[Storage Upload] --> B[DB Insert]
    B --> C[Queue Send]

    B -.->|失敗時| D[Storage Delete]

    style D fill:#f66,stroke:#333
```

---

## ファイルアップロードの補償トランザクション

### 処理フロー

以下の図は、ファイルアップロード時の補償トランザクションの流れを示しています。

```mermaid
sequenceDiagram
    autonumber
    participant Handler as CreateFileHandler
    participant Storage as S3
    participant DB as PostgreSQL
    participant Queue as SQS

    activate Handler
    Handler->>Storage: 1. Upload file
    Storage-->>Handler: OK

    rect rgba(0, 0, 0, 0.1)
        Note over Handler,DB: DB Transaction
        Handler->>DB: BEGIN
        DB-->>Handler: OK
        Handler->>DB: INSERT metadata
        DB-->>Handler: OK

        alt DB失敗
            Handler->>DB: ROLLBACK
            DB-->>Handler: OK
            Handler->>Storage: Delete file（補償処理）
            Storage-->>Handler: OK
            Note over Handler: エラー返却
        else DB成功
            Handler->>DB: COMMIT
            DB-->>Handler: OK
        end
    end

    Handler->>Queue: 3. Send message
    alt Queue失敗
        Note over Handler: ログ出力のみ<br/>（DBに記録済み）
    else Queue成功
        Queue-->>Handler: OK
    end
    deactivate Handler
```

### 実装例

```rust
/// ファイル作成ハンドラー（補償トランザクション付き）
pub struct CreateFileHandler {
    // Writer 接続プール
    writer_pool: PgPool,
    // ストレージリポジトリ（S3/Azure Blob）
    storage: Arc<dyn StorageRepository>,
    // キューリポジトリ（SQS/Azure Queue）
    queue: Arc<dyn QueueRepository>,
}

impl CreateFileHandler {
    pub async fn handle(&self, request: CreateFileRequest) -> Result<FileDto, ApplicationError> {
        // ========================================
        // 1. ストレージキー生成
        // ========================================
        // ファイルの保存先パスを決定
        // 日付ベースのパーティショニングで管理しやすくする
        let file_id = FileId::new();
        let storage_key = format!(
            "uploads/{}/{}/{}",
            Utc::now().format("%Y/%m"),  // 年/月でパーティション
            file_id,                       // ユニークID
            request.original_name          // 元のファイル名
        );

        // ========================================
        // 2. Storage にアップロード（最初に実行）
        // ========================================
        // 理由: Storage は比較的信頼性が高く、失敗しても影響が少ない
        self.storage
            .upload(&storage_key, request.data.clone(), &request.content_type)
            .await?;

        // ========================================
        // 3. ドメインエンティティ作成
        // ========================================
        let file = File::new(
            request.original_name,
            storage_key.clone(),  // clone: 補償処理で使用するため
            request.content_type,
            request.data.len() as i64,
        )?;

        // ========================================
        // 4. トランザクション開始
        // ========================================
        let mut tx = self.writer_pool.begin().await?;

        // ========================================
        // 5. DB 保存を試行
        // ========================================
        let result = FileWriteOperations::create(&mut *tx, &file).await;

        // DB 保存が失敗した場合の補償処理
        if let Err(e) = result {
            // トランザクションをロールバック
            tx.rollback().await.ok();

            // Storage からファイルを削除（補償トランザクション）
            // .ok(): 削除失敗は無視（孤立ファイルは定期バッチで清掃）
            self.storage.delete(&storage_key).await.ok();

            return Err(ApplicationError::from(e));
        }

        // ========================================
        // 6. コミット
        // ========================================
        if let Err(e) = tx.commit().await {
            // コミット失敗時も Storage から削除
            self.storage.delete(&storage_key).await.ok();
            return Err(ApplicationError::Internal(e.to_string()));
        }

        // ========================================
        // 7. Queue 送信（トランザクション外）
        // ========================================
        // DB コミット後に送信
        // 失敗しても DB に記録済みなので、バッチ処理で復旧可能
        let message = QueueMessage::file_uploaded(file.id());
        if let Err(e) = self.queue.send(&message).await {
            // エラーログのみ、処理は継続
            tracing::warn!(
                error = %e,
                file_id = %file.id(),
                "Failed to send queue message, will be processed by batch job"
            );
        }

        Ok(FileDto::from(file))
    }
}
```

### 失敗時の対応表

| ステップ         | 失敗時の対応     | 理由                                      |
| ---------------- | ---------------- | ----------------------------------------- |
| Storage Upload   | 処理中断         | まだ DB に記録がないため影響なし          |
| DB Insert/Commit | Storage から削除 | 孤立ファイルを防ぐ                        |
| Queue Send       | ログ出力のみ     | DB に記録済みのため、バッチ処理で復旧可能 |

---

## タスク作成の補償トランザクション

タスク作成は Storage を使わないため、よりシンプルです。

```rust
/// タスク作成ハンドラー
pub struct CreateTaskHandler {
    writer_pool: PgPool,
    queue_repo: Arc<dyn QueueRepository>,
}

impl CreateTaskHandler {
    pub async fn handle(&self, request: CreateTaskRequest) -> Result<TaskDto, ApplicationError> {
        // 1. バリデーション
        request.validate()?;

        // 2. ドメインエンティティを作成
        let task = Task::new(request.title, request.description)?;

        // 3. トランザクション開始
        let mut tx = self.writer_pool.begin().await?;

        // 4. DB 保存
        TaskWriteOperations::create(&mut *tx, &task).await?;

        // 5. コミット
        tx.commit().await?;

        // 6. Queue 送信（トランザクション外）
        // 失敗してもログのみ
        let message = QueueMessage::task_created(task.id());
        if let Err(e) = self.queue_repo.send(&message).await {
            tracing::warn!(error = %e, task_id = %task.id(), "Failed to send queue message");
        }

        Ok(TaskDto::from(task))
    }
}
```

### なぜ Queue 送信はトランザクション外か

```mermaid
flowchart TB
    subgraph Wrong["❌ トランザクション内で送信"]
        W1[BEGIN] --> W2[INSERT]
        W2 --> W3[Queue Send]
        W3 --> W4[COMMIT]
        W4 -.->|失敗| W5[メッセージは送信済み<br/>DBにデータなし]
    end

    subgraph Correct["✅ トランザクション外で送信"]
        C1[BEGIN] --> C2[INSERT]
        C2 --> C3[COMMIT]
        C3 --> C4[Queue Send]
        C4 -.->|失敗| C5[DBにデータあり<br/>バッチで復旧可能]
    end
```

| 方式                   | 問題                                                       |
| ---------------------- | ---------------------------------------------------------- |
| トランザクション内     | コミット失敗時、メッセージは送信済みだが DB にデータがない |
| **トランザクション外** | 送信失敗時、DB にデータがあるのでバッチで復旧可能          |

---

## Outbox パターン（発展）

より厳密な整合性が必要な場合、Outbox パターンを使用します。

### 概要

```mermaid
flowchart LR
    subgraph Transaction
        A[INSERT task] --> B[INSERT outbox]
    end

    B --> C[Outbox Poller]
    C --> D[Queue Send]
    D --> E[DELETE outbox]
```

1. 本体データと outbox テーブルを同一トランザクションで保存
2. 別プロセスが outbox を監視して Queue に送信
3. 送信成功後に outbox から削除

### outbox テーブル

```sql
CREATE TABLE app.outbox (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    aggregate_type VARCHAR(255) NOT NULL,  -- 'task', 'file'
    aggregate_id UUID NOT NULL,
    event_type VARCHAR(255) NOT NULL,      -- 'created', 'updated'
    payload JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    processed_at TIMESTAMPTZ
);

CREATE INDEX idx_outbox_unprocessed ON app.outbox(created_at)
    WHERE processed_at IS NULL;
```

> **Note**: 本書では Outbox パターンは発展的なトピックとして紹介のみにとどめます。
> 多くのユースケースでは、Queue 送信失敗時のバッチ復旧で十分です。

---

## マイグレーション管理

データベーススキーマの変更を安全に管理するために、sqlx が提供するマイグレーション機能を使用します。

**マイグレーションが重要な理由**:
- スキーマ変更の履歴を追跡できる
- チーム間でスキーマを同期できる
- ロールバック可能な変更管理
- CI/CD パイプラインでの自動適用

本セクションでは、sqlx-cli を使用したマイグレーションの作成・実行・管理方法を解説します。

### sqlx-cli のセットアップ

```bash
# sqlx-cli インストール
cargo install sqlx-cli --no-default-features --features postgres

# マイグレーション実行
sqlx migrate run --database-url postgres://postgres:postgres@localhost:5432/app

# マイグレーション作成
sqlx migrate add create_new_table
```

### Makefile コマンド

```makefile
# マイグレーション実行
migrate:
    sqlx migrate run --database-url $(DATABASE_URL)

# マイグレーション巻き戻し
migrate-down:
    sqlx migrate revert --database-url $(DATABASE_URL)

# オフラインモード用のクエリ準備
prepare:
    cargo sqlx prepare --workspace
```

### オフラインモード

CI/CD 環境では DB 接続なしでビルドするため、クエリ情報を事前生成します。

```bash
# クエリ情報を .sqlx/ に生成
cargo sqlx prepare --workspace

# Git にコミット
git add .sqlx/
git commit -m "Update sqlx query metadata"
```

---

## 動作確認

### マイグレーション実行

```bash
# Docker Compose 起動
make up

# マイグレーション実行
make migrate
```

### テーブル確認

```bash
# PostgreSQL に接続
docker compose exec postgres psql -U postgres -d app

# テーブル一覧
\dt app.*

# タスクテーブル確認
SELECT * FROM app.tasks;
```

### 補償トランザクションのテスト

```bash
# ファイルアップロード（成功ケース）
curl -X POST http://localhost:8000/files \
  -F "file=@test.txt"

# Storage を停止して失敗ケースをテスト
docker compose stop localstack

# ファイルアップロード（Storage 失敗）
curl -X POST http://localhost:8000/files \
  -F "file=@test.txt"
# → エラーレスポンス、DB にもデータなし
```

---

## まとめ

| コンポーネント         | 役割                         |
| ---------------------- | ---------------------------- |
| 補償トランザクション   | DB 失敗時に Storage から削除 |
| トランザクション外送信 | Queue 失敗時の復旧を可能に   |
| Outbox パターン        | より厳密な整合性保証（発展） |
| sqlx-cli               | マイグレーション管理         |

### 設計上のポイント

| 項目       | 選択                 | 理由                   |
| ---------- | -------------------- | ---------------------- |
| 分散整合性 | 補償トランザクション | 2PC より可用性重視     |
| Queue 送信 | トランザクション外   | 失敗時の復旧を容易に   |
| 孤立データ | 定期バッチで清掃     | 完璧な整合性より運用性 |

---

## 関連ドキュメント

### 本書の関連 Chapter

- Chapter 5: CQRS とデータベース基礎
- Chapter 11: エラーハンドリングと DLQ

### 外部リソース

- [sqlx GitHub](https://github.com/launchbadge/sqlx)
- [PostgreSQL ドキュメント](https://www.postgresql.org/docs/)
- [Outbox パターン](https://microservices.io/patterns/data/transactional-outbox.html)
- [Saga パターン](https://microservices.io/patterns/data/saga.html)

---

**Next →** Chapter 11: エラーハンドリングと DLQ
