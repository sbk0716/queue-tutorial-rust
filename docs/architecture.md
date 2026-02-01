# アーキテクチャ

## 全体構成

Clean Architectureの原則に基づき、5つのレイヤーで構成されています。
外側のレイヤーは内側のレイヤーに依存し、内側は外側を知りません。

### レイヤー一覧

| レイヤー       | クレート         | 責務                                                            |
| -------------- | ---------------- | --------------------------------------------------------------- |
| Presentation   | `api`, `worker`  | HTTP API、キューポーリング、ヘルスチェック                      |
| Application    | `application`    | ユースケース実装（CQRS ハンドラー）、トランザクション管理       |
| Domain         | `domain`         | ビジネスロジック、エンティティ、値オブジェクト、リポジトリtrait |
| Infrastructure | `infrastructure` | DB操作（Generic Executor）、キュー、ストレージの具体実装        |
| Shared         | `shared`         | 設定、テレメトリ、共通型                                        |

### Application Layer 詳細

| 種別     | ハンドラー                                       |
| -------- | ------------------------------------------------ |
| Commands | CreateTask, UpdateStatus, DeleteTask, CreateFile |
| Queries  | GetTask, ListTasks, GetFile, ListFiles           |

### Infrastructure Layer 詳細

| コンポーネント | 実装                                                  |
| -------------- | ----------------------------------------------------- |
| Database       | PostgreSQL (sqlx) - Writer/Reader分離、リポジトリ実装 |
| Queue          | AWS SQS / Azure Queue Storage                         |
| Storage        | AWS S3 / Azure Blob Storage                           |

### レイヤー依存関係

以下の図は、各レイヤー間の依存関係を示しています。外側のレイヤーから内側のレイヤーへの依存のみを許可します。

```mermaid
flowchart TB
    API["API Server"] -->|uses| Commands
    API -->|uses| Queries
    Worker -->|uses| Commands

    Commands -->|calls| Domain
    Commands -->|calls| Infra
    Queries -->|calls| Infra

    Domain -->|defines| Traits["Repository Traits"]
    Infra["Infrastructure"] -->|implements| Traits

    Infra -->|uses sqlx| DB[(PostgreSQL)]
    Infra -->|provides| Queue[(Queue)]
    Infra -->|provides| Storage[(Storage)]
```

## プロジェクト構成

```
queue-tutorial-rust/
├── Cargo.toml              # Workspace設定
├── compose.yaml            # Docker Compose
├── Makefile                # 便利コマンド
├── config/
│   ├── local.yaml          # ローカル開発（LocalStack）
│   └── local-azure.yaml    # ローカル開発（Azurite）
├── migrations/             # SQLマイグレーション
├── scripts/
│   ├── localstack/         # LocalStack init hooks（自動実行）
│   ├── azurite/            # Azurite初期化スクリプト（自動実行）
│   └── demo.sh             # 動作確認
└── crates/
    ├── shared/             # 共有カーネル
    ├── domain/             # ドメイン層
    ├── application/        # アプリケーション層
    ├── infrastructure/     # インフラ層
    ├── api/                # APIサーバー
    └── worker/             # Workerプロセス
```

## CQRS パターン

Command Query Responsibility Segregation を採用し、読み取りと書き込みの責務を分離しています。

| 種別    | 操作                   | 接続先DB | 説明         |
| ------- | ---------------------- | -------- | ------------ |
| Command | Create, Update, Delete | Writer   | 書き込み操作 |
| Query   | Get, List              | Reader   | 読み取り操作 |

Aurora等でWriter/Readerエンドポイントが分離されている環境に対応。
ローカル開発では同一エンドポイントを使用。

## トランザクション管理

### 設計思想

本システムでは、**データ整合性**と**障害復旧性**のバランスを重視した設計を採用しています。

| 原則               | 説明                                                                      |
| ------------------ | ------------------------------------------------------------------------- |
| DB操作の原子性     | 複数のDB操作は必ずトランザクション内で実行し、部分的な更新を防ぐ          |
| 外部システムの分離 | Queue/Storageへの操作はDBコミット後に実行し、ロールバック不可を前提とする |
| 障害時の復旧可能性 | 失敗時は補償処理でリカバリ、または手動復旧可能な状態を維持                |

### トランザクション境界

**Application Layer（Commandハンドラー）** がトランザクション境界となります。以下の図は、トランザクションのライフサイクルを示しています。

```mermaid
sequenceDiagram
    autonumber
    participant Handler as Command Handler
    participant Pool as PgPool
    participant Tx as Transaction
    participant Repo as Repository<br/>(Infrastructure Layer)
    participant DB as PostgreSQL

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
```

この設計により:
- **Commandハンドラー**がトランザクションのライフサイクルを管理
- **リポジトリ**は渡された Executor で SQL を実行するだけ
- トランザクションの開始・終了ポイントが明確

### なぜApplication Layerがトランザクション境界なのか

| 選択肢            | 問題点                                                       |
| ----------------- | ------------------------------------------------------------ |
| Repository層      | 複数リポジトリにまたがる操作でトランザクションを共有できない |
| Infrastructure層  | ビジネスロジックと技術的関心が混在する                       |
| **Application層** | ユースケース単位でトランザクションを管理でき、責務が明確     |

### Generic Executor パターン

リポジトリ操作を `PgPool` でも `Transaction` でも実行可能にする設計パターンです。

```rust
// Infrastructure Layer のリポジトリ実装
impl TaskWriteOperations {
    pub async fn create<'e, E>(executor: E, task: &Task) -> Result<(), InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,  // PgPool でも Transaction でも受け付ける
    {
        sqlx::query("INSERT INTO ...")
            .execute(executor)
            .await?;
        Ok(())
    }
}

// Application Layer での使用例
use infrastructure::database::TaskWriteOperations;

let mut tx = pool.begin().await?;
TaskWriteOperations::create(&mut *tx, &task).await?;  // Transaction を渡す
tx.commit().await?;
```

**採用理由**:
- トランザクションの有無をリポジトリが意識しない
- テスト時にトランザクションロールバックでデータをクリーンアップ可能
- 同一インターフェースで柔軟な呼び出しが可能
- trait を使わないのでコンパイル時間が短く、コードもシンプル

### 分散トランザクションへのアプローチ

本システムでは **2相コミット（2PC）を採用しない** 方針です。

**理由**:
- PostgreSQL、S3、SQS は異なるシステムであり、分散トランザクションコーディネーターが存在しない
- 2PCは可用性を犠牲にする（CAP定理）
- 結果整合性で十分なユースケースである

代わりに **補償トランザクション（Compensating Transaction）** を採用します。以下の図は、DB 失敗時に Storage からファイルを削除する補償処理の流れを示しています。

```mermaid
sequenceDiagram
    autonumber
    participant Handler as CreateFileHandler
    participant Storage as S3
    participant DB as PostgreSQL
    participant Queue as SQS

    Handler->>Storage: 1. Upload file
    Storage-->>Handler: OK

    rect rgba(0, 0, 0, 0.1)
        Note over Handler,DB: DB Transaction
        Handler->>DB: BEGIN
        Handler->>DB: INSERT file metadata

        alt DB失敗
            Handler->>DB: ROLLBACK
            Handler->>Storage: Delete file（補償処理）
            Note over Handler: エラー返却
        else DB成功
            Handler->>DB: COMMIT
        end
    end

    Handler->>Queue: 3. Send message
    alt Queue失敗
        Note over Handler: ログ出力のみ<br/>（DBに記録済み）
    end

    Handler-->>Handler: 成功レスポンス
```

| ステップ         | 失敗時の対応    | 理由                                     |
| ---------------- | --------------- | ---------------------------------------- |
| Storage Upload   | 処理中断        | まだDBに記録がないため影響なし           |
| DB Insert/Commit | Storageから削除 | 孤立ファイルを防ぐ                       |
| Queue Send       | ログ出力のみ    | DBに記録済みのため、バッチ処理で復旧可能 |

### 設計上のトレードオフ

| 項目            | 現在の選択         | トレードオフ                                             |
| --------------- | ------------------ | -------------------------------------------------------- |
| 一貫性モデル    | 結果整合性         | 強整合性が必要な場合は要再設計                           |
| べき等性        | 未実装             | リトライ時の重複防止が必要な場合は要検討                 |
| Saga パターン   | 簡易版（補償のみ） | 複雑なワークフローには Saga オーケストレーター導入を検討 |
| Outbox パターン | 未採用             | At-least-once 保証が必要な場合は導入を検討               |

詳細な処理フローは [シーケンス図](sequence-diagrams.md) を参照。

## 処理フロー

各APIエンドポイントの詳細な処理フローは [シーケンス図](sequence-diagrams.md) を参照してください。

## 技術スタック

| 分類          | 技術                                |
| ------------- | ----------------------------------- |
| 言語          | Rust 1.85                           |
| Web Framework | Axum 0.8                            |
| Async Runtime | Tokio                               |
| Database      | PostgreSQL (sqlx)                   |
| Queue         | AWS SQS / Azure Queue Storage       |
| Storage       | AWS S3 / Azure Blob Storage         |
| Local Dev     | LocalStack, Azurite, Docker Compose |
