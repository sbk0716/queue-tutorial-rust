# CQRS とデータベース基礎

**目的**: CQRS パターンと sqlx を使用したデータベース操作の基礎を学ぶ
**対象**: PostgreSQL と非同期データベース操作を学びたい開発者

---

> 📍 **Step 1 / 3**: Queue + PostgreSQL（基礎）
>
> 本 Chapter は、シンプルなキューシステムを構築する Step 1 の一部です。
> API と Worker の実装に入る前に、データベース操作の基本パターンを理解します。
>
> **Step 1 で構築するシステム:**
> `API → PostgreSQL → Queue → Worker → PostgreSQL 更新`

---

## この Chapter で学ぶこと

| トピック           | 説明                                         |
| ------------------ | -------------------------------------------- |
| CQRS パターン      | 読み取りと書き込みの分離                     |
| Writer/Reader 分離 | Aurora 等のリードレプリカ対応                |
| Generic Executor   | PgPool と Transaction の統一インターフェース |
| sqlx の基本        | コンパイル時検証、非同期クエリ               |

これらの概念を理解した上で、「Chapter 6: API から Queue へ投入」以降の実装に進みます。

---

## なぜ PostgreSQL を使うのか

本書では、Azure Table Storage ではなく PostgreSQL を採用しています。

### 比較表

| 観点             | PostgreSQL             | Azure Table Storage                  |
| ---------------- | ---------------------- | ------------------------------------ |
| トランザクション | ACID 完全対応          | 限定的（エンティティグループ内のみ） |
| クエリ           | SQL（JOIN、CTE、集計） | PartitionKey/RowKey のみ             |
| CQRS             | Writer/Reader 分離可能 | 単一エンドポイント                   |
| スキーマ         | 明確なスキーマ定義     | スキーマレス                         |
| 整合性           | 強整合性               | 結果整合性                           |

> **選定理由**: トランザクションによるデータ整合性と、Aurora 等の Writer/Reader エンドポイント分離に対応するため PostgreSQL を選択しました。

---

## CQRS パターン

Command Query Responsibility Segregation（CQRS）は、読み取りと書き込みの責務を分離する設計パターンです。

### システム構成

以下の図は、API Server の Commands と Worker の Processor が Writer エンドポイントに接続し、Queries が Reader エンドポイントに接続する構成を示しています。Aurora や Azure SQL Database などのマネージドサービスでは Writer と Reader が物理的に分離されており、読み取り負荷を複数の Reader レプリカに分散できます。

```mermaid
flowchart TB
    subgraph API["API Server"]
        Commands[Commands]
        Queries[Queries]
    end

    subgraph Worker["Worker"]
        Processor[Processor]
    end

    subgraph Database["PostgreSQL"]
        Writer[(Writer<br/>INSERT/UPDATE/DELETE)]
        Reader[(Reader<br/>SELECT)]
    end

    Commands -->|"write"| Writer
    Processor -->|"write"| Writer
    Queries -->|"read"| Reader
```

### 分離の目的

| 種別    | 操作                   | 接続先 | 特徴                         |
| ------- | ---------------------- | ------ | ---------------------------- |
| Command | INSERT, UPDATE, DELETE | Writer | トランザクション必須         |
| Query   | SELECT                 | Reader | 読み取り専用、キャッシュ可能 |

### Aurora での活用

AWS Aurora では Writer/Reader エンドポイントが分離されています。

```mermaid
flowchart LR
    subgraph Production["本番環境"]
        API[API Server]
        Worker[Worker]
    end

    subgraph Aurora["Aurora Cluster"]
        Writer[(Writer<br/>writer.cluster.rds)]
        Reader1[(Reader 1<br/>reader.cluster.rds)]
        Reader2[(Reader 2)]
    end

    API -->|Write| Writer
    API -->|Read| Reader1
    Worker -->|Write| Writer
    Writer -.->|Replication| Reader1
    Writer -.->|Replication| Reader2
```

```bash
# 本番環境（ECS タスク定義などで設定）
APP__DATABASE__WRITER__URL=postgres://admin:password@writer.cluster.rds.amazonaws.com:5432/app
APP__DATABASE__READER__URL=postgres://admin:password@reader.cluster.rds.amazonaws.com:5432/app
```

ローカル開発では同一エンドポイントを使用しますが、本番と同じコードパスで動作します。

```yaml
# config/local.yaml
database:
  writer:
    url: postgres://postgres:postgres@localhost:5432/app
  reader:
    url: postgres://postgres:postgres@localhost:5432/app  # 同じ URL
```

---

## sqlx の特徴

sqlx は Rust の非同期 SQL ツールキットです。ORM ではなく、生の SQL を型安全に扱えます。

| 機能             | 説明                               |
| ---------------- | ---------------------------------- |
| コンパイル時検証 | SQL クエリを実際の DB に対して検証 |
| 非同期対応       | Tokio 完全サポート                 |
| マイグレーション | 組み込みマイグレーションツール     |
| 接続プール       | 効率的な接続管理                   |
| 型安全           | Rust の型とマッピング              |

### 依存関係

```toml
# Cargo.toml
[dependencies]
sqlx = { version = "0.8", features = [
    "runtime-tokio",    # Tokio ランタイム
    "postgres",         # PostgreSQL ドライバ
    "uuid",             # UUID 型サポート
    "chrono",           # 日時型サポート
]}
```

---

## Writer/Reader 接続プール

### DatabasePools 構造体

```rust
// sqlx::postgres: PostgreSQL 用の接続プールと設定オプション
use sqlx::postgres::{PgPool, PgPoolOptions};
use std::time::Duration;

/// データベース接続プール（Writer/Reader分離）
/// Aurora や Azure SQL Database のリードレプリカに対応
// #[derive(Clone)]: PgPool は内部で Arc を使用しているため、
// Clone しても実際のコネクションは共有される（コピーではない）
#[derive(Clone)]
pub struct DatabasePools {
    /// Writer接続（INSERT/UPDATE/DELETE用）
    /// Aurora の場合: writer.cluster.rds.amazonaws.com
    pub writer: PgPool,
    /// Reader接続（SELECT用）
    /// Aurora の場合: reader.cluster.rds.amazonaws.com
    pub reader: PgPool,
}

impl DatabasePools {
    /// 接続プールを作成する
    /// Writer と Reader で別々のプールを作成し、負荷分散を実現
    pub async fn new(config: &DatabaseConfig) -> Result<Self, DatabaseError> {
        // ========================================
        // Writer 接続プール（書き込み用）
        // ========================================
        let writer = PgPoolOptions::new()
            // max_connections: プール内の最大接続数
            .max_connections(config.writer.max_connections)
            // min_connections: 常時保持する最小接続数
            .min_connections(config.writer.min_connections)
            // acquire_timeout: 接続取得のタイムアウト
            .acquire_timeout(Duration::from_secs(config.writer.acquire_timeout_secs))
            // idle_timeout: アイドル接続のタイムアウト
            .idle_timeout(Duration::from_secs(config.writer.idle_timeout_secs))
            // max_lifetime: 接続の最大生存時間
            .max_lifetime(Duration::from_secs(config.writer.max_lifetime_secs))
            // connect: 非同期で接続を確立
            .connect(&config.writer.url)
            .await?;

        // ========================================
        // Reader 接続プール（読み取り用）
        // ========================================
        let reader = PgPoolOptions::new()
            .max_connections(config.reader.max_connections)
            .min_connections(config.reader.min_connections)
            .acquire_timeout(Duration::from_secs(config.reader.acquire_timeout_secs))
            .idle_timeout(Duration::from_secs(config.reader.idle_timeout_secs))
            .max_lifetime(Duration::from_secs(config.reader.max_lifetime_secs))
            .connect(&config.reader.url)
            .await?;

        // 接続モードをログに出力
        if config.writer.url == config.reader.url {
            tracing::info!("Database: Single endpoint mode (local)");
        } else {
            tracing::info!("Database: Writer/Reader separation mode");
        }

        Ok(Self { writer, reader })
    }
}
```

### 接続プール設定

| パラメータ           | デフォルト | 説明                       |
| -------------------- | ---------- | -------------------------- |
| max_connections      | 10         | 最大接続数                 |
| min_connections      | 1          | 最小接続数                 |
| acquire_timeout_secs | 30         | 接続取得タイムアウト       |
| idle_timeout_secs    | 600        | アイドル接続のタイムアウト |
| max_lifetime_secs    | 1800       | 接続の最大生存時間         |

---

## Generic Executor パターン

リポジトリ操作を `PgPool` でも `Transaction` でも実行可能にする設計パターンです。

### なぜ Generic Executor か

Generic Executor パターンを使わない場合、`PgPool` 用と `Transaction` 用で別々のメソッドが必要になります。

| アプローチ                | メソッド数           | 問題点                         |
| ------------------------- | -------------------- | ------------------------------ |
| **Generic Executor なし** | 2つ（Pool版 + Tx版） | コード重複、メンテナンスコスト |
| **Generic Executor あり** | 1つ                  | 統一インターフェース           |

#### コード比較

**Generic Executor なし（コード重複）**

```rust
impl TaskWriteOperations {
    // PgPool 用
    pub async fn create_with_pool(pool: &PgPool, task: &Task) -> Result<()> {
        sqlx::query("INSERT INTO tasks ...").execute(pool).await?;
        Ok(())
    }

    // Transaction 用（ほぼ同じコード）
    pub async fn create_with_tx(tx: &mut Transaction<'_, Postgres>, task: &Task) -> Result<()> {
        sqlx::query("INSERT INTO tasks ...").execute(&mut **tx).await?;
        Ok(())
    }
}
```

**Generic Executor あり（統一インターフェース）**

```rust
impl TaskWriteOperations {
    // PgPool でも Transaction でも動作
    pub async fn create<'e, E>(executor: E, task: &Task) -> Result<()>
    where
        E: sqlx::PgExecutor<'e>,
    {
        sqlx::query("INSERT INTO tasks ...").execute(executor).await?;
        Ok(())
    }
}

// 使用例
TaskWriteOperations::create(&pool, &task).await?;      // Pool
TaskWriteOperations::create(&mut *tx, &task).await?;   // Transaction
```

`E: PgExecutor<'e>` という trait bound により、呼び出し側は PgPool でも Transaction でも同じメソッドを使用できます。

---

## 書き込み操作の実装

### TaskWriteOperations

```rust
/// タスク書き込み操作
/// CQRS の Command 側を担当
pub struct TaskWriteOperations;

impl TaskWriteOperations {
    /// タスクを作成する
    // <'e, E>: ライフタイムパラメータとジェネリック型
    // 'e: Executor の有効期間を表す
    pub async fn create<'e, E>(executor: E, task: &Task) -> Result<(), InfrastructureError>
    where
        // sqlx::PgExecutor<'e>: PgPool でも Transaction でも受け付ける
        // これが Generic Executor パターンの核心
        E: sqlx::PgExecutor<'e>,
    {
        // sqlx::query: 生の SQL クエリを実行
        // r"...": raw string literal（エスケープ不要）
        sqlx::query(
            r"
            INSERT INTO tasks (id, title, description, status, retry_count, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ",
        )
        // .bind(): パラメータを順番にバインド（$1, $2, ...）
        // SQL インジェクション対策として必須
        .bind(task.id().as_uuid())
        .bind(task.title())
        .bind(task.description())
        // to_string(): TaskStatus enum を文字列に変換
        .bind(task.status().to_string())
        // as i32: Rust の u32 を PostgreSQL の INTEGER に変換
        .bind(task.retry_count() as i32)
        .bind(task.created_at())
        .bind(task.updated_at())
        // execute: INSERT/UPDATE/DELETE 用（戻り値は行数）
        .execute(executor)
        .await?;

        Ok(())
    }

    /// タスクを更新する
    pub async fn update<'e, E>(executor: E, task: &Task) -> Result<(), InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        // result: 更新された行数を含む
        let result = sqlx::query(
            r"
            UPDATE tasks
            SET title = $2, description = $3, status = $4,
                retry_count = $5, updated_at = $6
            WHERE id = $1
            ",
        )
        .bind(task.id().as_uuid())
        .bind(task.title())
        .bind(task.description())
        .bind(task.status().to_string())
        .bind(task.retry_count() as i32)
        .bind(task.updated_at())
        .execute(executor)
        .await?;

        // rows_affected(): 更新された行数を取得
        // 0 の場合はタスクが存在しない
        if result.rows_affected() == 0 {
            return Err(InfrastructureError::Database(format!(
                "Task not found: {}",
                task.id()
            )));
        }

        Ok(())
    }
}
```

---

## 読み取り操作の実装

### TaskRow 構造体

```rust
/// DBから取得したタスク行
/// Infrastructure 層専用の中間構造体
// #[derive(sqlx::FromRow)]: クエリ結果を自動的にマッピング
// フィールド名が DB カラム名と一致する必要がある
#[derive(sqlx::FromRow)]
pub struct TaskRow {
    pub id: uuid::Uuid,
    pub title: String,
    // Option<String>: NULL 可能なカラムに対応
    pub description: Option<String>,
    // DB では文字列、後で TaskStatus にパース
    pub status: String,
    // PostgreSQL の INTEGER → Rust の i32
    pub retry_count: i32,
    // TIMESTAMPTZ → DateTime<Utc>
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}
```

### TaskReadOperations

```rust
/// タスク読み取り操作
/// CQRS の Query 側を担当
pub struct TaskReadOperations;

impl TaskReadOperations {
    /// IDでタスクを取得する
    /// 戻り値: Option<Task> - 存在しない場合は None
    pub async fn find_by_id<'e, E>(
        executor: E,
        id: &TaskId,
    ) -> Result<Option<Task>, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        // sqlx::query_as: 結果を指定した型（TaskRow）に自動マッピング
        let row: Option<TaskRow> = sqlx::query_as(
            "SELECT id, title, description, status, retry_count,
                    created_at, updated_at
             FROM tasks WHERE id = $1",
        )
        .bind(id.as_uuid())
        // fetch_optional: 0 件または 1 件を取得（0 件は None）
        .fetch_optional(executor)
        .await?;

        // map + transpose: Option<TaskRow> → Result<Option<Task>>
        // TaskRow から Task への変換（TryFrom 実装が必要）
        row.map(Task::try_from).transpose()
    }

    /// 全タスクを取得する
    /// created_at の降順でソート
    pub async fn find_all<'e, E>(executor: E) -> Result<Vec<Task>, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let rows: Vec<TaskRow> = sqlx::query_as(
            "SELECT id, title, description, status, retry_count,
                    created_at, updated_at
             FROM tasks ORDER BY created_at DESC",
        )
        // fetch_all: 全件を Vec として取得
        .fetch_all(executor)
        .await?;

        // into_iter + map + collect: Vec<TaskRow> → Result<Vec<Task>>
        rows.into_iter().map(Task::try_from).collect()
    }
}
```

### sqlx クエリメソッドの使い分け

sqlx では、クエリの実行方法によって戻り値の型が異なります。

| メソッド         | 戻り値          | 用途                             |
| ---------------- | --------------- | -------------------------------- |
| `fetch_one`      | `T`             | 必ず 1 件取得（0 件はエラー）    |
| `fetch_optional` | `Option<T>`     | 0 件または 1 件取得              |
| `fetch_all`      | `Vec<T>`        | 全件取得                         |
| `execute`        | `PgQueryResult` | INSERT/UPDATE/DELETE（行数取得） |

> **注意**: `fetch_one` は結果が 0 件の場合 `RowNotFound` エラーを返します。
> 存在確認が必要な場合は `fetch_optional` を使用してください。

---

## Executor の使い分け

| 操作種別           | 渡す Executor      | 理由                                       |
| ------------------ | ------------------ | ------------------------------------------ |
| 読み取り専用       | `PgPool`（Reader） | トランザクション不要、Reader で負荷分散    |
| 単発の書き込み     | `Transaction`      | 障害時の一貫性を保証                       |
| 複数操作の書き込み | `Transaction`      | 原子性を保証（Task + File を同時更新など） |

> **重要**: Write 系の操作は、たとえ単発でも `Transaction` を使用してください。
> 障害発生時にデータが不整合な状態になることを防ぎます。

---

## トランザクションの基本

### Application Layer でのトランザクション管理

Command ハンドラーがトランザクション境界となります。

```rust
/// タスク作成ハンドラー（CQRS コマンド）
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

        // 4. DB 保存（トランザクション内）
        TaskWriteOperations::create(&mut *tx, &task).await?;

        // 5. トランザクションをコミット
        tx.commit().await?;

        // 6. キューに送信（トランザクション外）
        let message = QueueMessage::task_created(task.id());
        self.queue_repo.send(&message).await?;

        Ok(TaskDto::from(task))
    }
}
```

### トランザクション境界の図

```mermaid
sequenceDiagram
    autonumber
    participant Handler as Command Handler
    participant Pool as PgPool
    participant Tx as Transaction
    participant Repo as Repository
    participant DB as PostgreSQL

    activate Handler
    Handler->>Pool: begin()
    Pool-->>Handler: Transaction

    rect rgba(0, 0, 0, 0.1)
        Note over Handler,DB: トランザクション内
        Handler->>Repo: create(&mut tx, entity)
        Repo->>Tx: execute(SQL)
        Tx->>DB: INSERT
        DB-->>Tx: OK
        Tx-->>Repo: OK
        Repo-->>Handler: OK
    end

    Handler->>Tx: commit()
    Tx->>DB: COMMIT
    DB-->>Tx: OK
    Tx-->>Handler: OK
    deactivate Handler
```

### なぜ Application Layer がトランザクション境界か

| 選択肢             | 問題点                                                       |
| ------------------ | ------------------------------------------------------------ |
| Repository 層      | 複数リポジトリにまたがる操作でトランザクションを共有できない |
| Infrastructure 層  | ビジネスロジックと技術的関心が混在                           |
| **Application 層** | ユースケース単位でトランザクションを管理でき、責務が明確     |

---

## テーブル設計

### tasks テーブル

```sql
-- migrations/20260131000001_create_tasks.sql
CREATE TABLE IF NOT EXISTS app.tasks (
    id UUID PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    description TEXT,
    status VARCHAR(50) NOT NULL DEFAULT 'pending',
    retry_count INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- インデックス
CREATE INDEX IF NOT EXISTS idx_tasks_status ON app.tasks(status);
CREATE INDEX IF NOT EXISTS idx_tasks_created_at ON app.tasks(created_at DESC);
```

### files テーブル

```sql
-- migrations/20260131000002_create_files.sql
CREATE TABLE IF NOT EXISTS app.files (
    id UUID PRIMARY KEY,
    original_name VARCHAR(255) NOT NULL,
    storage_key VARCHAR(512) NOT NULL,
    content_type VARCHAR(255) NOT NULL,
    size_bytes BIGINT NOT NULL,
    status VARCHAR(50) NOT NULL DEFAULT 'uploading',
    error_message TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- インデックス
CREATE INDEX IF NOT EXISTS idx_files_status ON app.files(status);
CREATE INDEX IF NOT EXISTS idx_files_created_at ON app.files(created_at DESC);
```

---

## まとめ

| コンポーネント      | 役割                         |
| ------------------- | ---------------------------- |
| CQRS                | 読み取りと書き込みの責務分離 |
| DatabasePools       | Writer/Reader 接続プール管理 |
| Generic Executor    | PgPool と Transaction の統一 |
| TaskWriteOperations | タスク書き込み（Command 側） |
| TaskReadOperations  | タスク読み取り（Query 側）   |

### 次の Chapter へ

この Chapter で学んだ CQRS と Generic Executor パターンを使って、
「Chapter 6: API から Queue へ投入」では API エンドポイントからキューへメッセージを投入する実装を行います。

---

## 関連ドキュメント

### 外部リソース

- [sqlx GitHub](https://github.com/launchbadge/sqlx)
- [PostgreSQL ドキュメント](https://www.postgresql.org/docs/)
- [AWS Aurora](https://aws.amazon.com/rds/aurora/)
- [CQRS パターン](https://learn.microsoft.com/ja-jp/azure/architecture/patterns/cqrs)

---

**Next →** Chapter 6: API から Queue へ投入
