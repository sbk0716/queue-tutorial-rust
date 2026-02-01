# エラーハンドリングと DLQ

**目的**: レイヤー別エラー型設計、ポイズンメッセージ対策、Dead Letter Queue（DLQ）を学ぶ
**対象**: 本番運用を見据えたエラー処理を学びたい開発者

---

> 📍 **Step 3 / 3**: エラーハンドリングと本番品質
>
> 本Chapterは、本番環境で運用するための品質強化を行う Step 3 の一部です。

---

## エラーハンドリングの設計

### レイヤー別エラー型

Clean Architecture では、各レイヤーに専用のエラー型を定義し、上位レイヤーへ変換しながら伝播させます。以下の図は、エラーがどのように変換されるかを示しています。Infrastructure 層や Domain 層のエラーは Application 層で集約され、最終的に Presentation 層で HTTP ステータスコードに変換されます。この設計により、内部実装の詳細（DB エラーメッセージ等）が外部に漏れることを防ぎ、セキュリティとメンテナンス性を向上させています。

```mermaid
flowchart TB
    subgraph API["Presentation Layer"]
        ApiError["ApiError<br/>HTTP ステータスコード"]
    end

    subgraph App["Application Layer"]
        AppError["ApplicationError<br/>ユースケースエラー"]
    end

    subgraph Domain["Domain Layer"]
        DomainError["DomainError<br/>ビジネスルール違反"]
    end

    subgraph Infra["Infrastructure Layer"]
        InfraError["InfrastructureError<br/>外部サービスエラー"]
    end

    InfraError -->|convert| AppError
    DomainError -->|convert| AppError
    AppError -->|convert| ApiError
```

### なぜレイヤー別にエラー型を分けるか

| 方式           | メリット                 | デメリット               |
| -------------- | ------------------------ | ------------------------ |
| **レイヤー別** | 責務明確、変換で情報隠蔽 | 変換コードが必要         |
| 単一エラー型   | シンプル                 | 責務混在、情報漏洩リスク |

---

## thiserror クレートの活用

本書のエラー型はすべて `thiserror` クレートを使用して定義しています。
このセクションでは、`thiserror` の主要機能を説明します。

### 主要機能

```rust
use thiserror::Error;

/// thiserror の主要機能デモ
#[derive(Debug, Error)]
pub enum MyError {
    // ========================================
    // 固定メッセージ
    // ========================================
    // 引数なし、固定文字列のみ
    #[error("Something went wrong")]
    Simple,

    // ========================================
    // フォーマット文字列
    // ========================================
    // {0}: タプル構造体の最初の要素
    #[error("Invalid value: {0}")]
    InvalidValue(String),

    // ========================================
    // 名前付きフィールド
    // ========================================
    // {entity}, {id}: フィールド名でアクセス
    #[error("Entity {entity} with id {id} not found")]
    NotFound { entity: String, id: String },

    // ========================================
    // #[from]: 自動変換 + source() 実装
    // ========================================
    // From<std::io::Error> for MyError を自動生成
    // ? 演算子で io::Error → MyError::Io に変換可能
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    // ========================================
    // #[source]: source() のみ実装（From なし）
    // ========================================
    // error.source() で内部エラーを取得可能
    // ただし ? 演算子での自動変換はできない
    #[error("Database error")]
    Database(#[source] sqlx::Error),
}
```

### #[from] vs #[source]

| 属性        | 機能                                | From 実装 |
| ----------- | ----------------------------------- | --------- |
| `#[from]`   | source() を実装 + From トレイト生成 | あり      |
| `#[source]` | source() のみ実装                   | なし      |

---

## DomainError

ビジネスルール違反を表現するエラー型です。

```rust
// thiserror: エラー型を簡潔に定義できるマクロを提供
// #[error("...")] で Display トレイトを自動実装
use thiserror::Error;

/// ドメイン層のエラー型
/// ビジネスルール違反を表現する
// #[derive(Debug)]: デバッグ出力用
// #[derive(Error)]: std::error::Error トレイトを自動実装
#[derive(Debug, Error)]
pub enum DomainError {
    /// バリデーションエラー
    // #[error("...")]: Display トレイトのフォーマット
    // {0}: タプル構造体の最初の要素を展開
    #[error("Validation error: {0}")]
    Validation(String),

    /// エンティティが見つからない
    // 名前付きフィールド: {entity}, {id} でアクセス
    #[error("Entity not found: {entity} with id {id}")]
    NotFound { entity: String, id: String },

    /// 不正な状態遷移
    // 例: pending → completed は NG（processing を経由する必要あり）
    #[error("Invalid state transition: {from} -> {to}")]
    InvalidStateTransition { from: String, to: String },

    /// キューエラー（リポジトリトレイトで使用）
    // Domain 層はインフラ詳細を知らないため、文字列で抽象化
    #[error("Queue error: {0}")]
    Queue(String),

    /// ストレージエラー（リポジトリトレイトで使用）
    #[error("Storage error: {0}")]
    Storage(String),
}
```

### 使用例

```rust
impl Task {
    /// タスクを新規作成する
    /// ドメインルール: タイトルは必須、255文字以内
    pub fn new(title: String, description: Option<String>) -> Result<Self, DomainError> {
        // ========================================
        // タイトルのバリデーション（ドメインルール）
        // ========================================
        if title.is_empty() {
            // .into(): &str → String に変換
            return Err(DomainError::Validation("Title cannot be empty".into()));
        }
        if title.len() > 255 {
            return Err(DomainError::Validation("Title too long".into()));
        }

        // バリデーション通過 → エンティティ作成
        Ok(Self { /* ... */ })
    }

    /// タスクを完了状態にする
    /// ドメインルール: processing 状態からのみ completed に遷移可能
    pub fn complete(&mut self) -> Result<(), DomainError> {
        // 状態遷移の検証
        // pending → completed は NG（processing を経由する必要あり）
        if self.status != TaskStatus::Processing {
            return Err(DomainError::InvalidStateTransition {
                from: self.status.to_string(),
                to: "completed".into(),
            });
        }
        // 状態を更新
        self.status = TaskStatus::Completed;
        Ok(())
    }
}
```

---

## InfrastructureError

外部サービス（DB、キュー、ストレージ）のエラーを表現します。

```rust
use thiserror::Error;

/// インフラストラクチャ層のエラー型
/// 外部サービス（DB、キュー、ストレージ）のエラーを表現
// Domain 層から独立: sqlx など具体的なライブラリに依存
#[derive(Debug, Error)]
pub enum InfrastructureError {
    /// データベースエラー
    // PostgreSQL 接続失敗、クエリエラーなど
    #[error("Database error: {0}")]
    Database(String),

    /// キューエラー
    // SQS/Azure Queue の操作失敗
    #[error("Queue error: {0}")]
    Queue(String),

    /// ストレージエラー
    // S3/Azure Blob の操作失敗
    #[error("Storage error: {0}")]
    Storage(String),

    /// 接続エラー
    // ネットワーク障害、タイムアウトなど
    #[error("Connection error: {0}")]
    Connection(String),
}

// ========================================
// sqlx::Error からの自動変換
// ========================================
// From トレイトを実装することで、? 演算子で自動変換
// 例: sqlx::query(...).await? → InfrastructureError::Database
impl From<sqlx::Error> for InfrastructureError {
    fn from(err: sqlx::Error) -> Self {
        // to_string(): エラーメッセージを文字列化
        InfrastructureError::Database(err.to_string())
    }
}
```

---

## ApplicationError

ユースケースレベルのエラーを表現し、下位レイヤーのエラーを集約します。

```rust
// 下位レイヤーのエラー型をインポート
use domain::DomainError;
use infrastructure::InfrastructureError;
use thiserror::Error;

/// アプリケーション層のエラー型
/// 下位レイヤー（Domain, Infrastructure）のエラーを集約
/// Presentation 層への橋渡し役
#[derive(Debug, Error)]
pub enum ApplicationError {
    /// バリデーションエラー（Application 層で検出）
    #[error("Validation error: {0}")]
    Validation(String),

    /// リソースが見つからない
    #[error("Not found: {0}")]
    NotFound(String),

    /// ドメインエラー（Domain 層から伝播）
    // #[from]: DomainError → ApplicationError::Domain の自動変換を生成
    // ? 演算子で自動的にこの変換が適用される
    #[error("Domain error: {0}")]
    Domain(#[from] DomainError),

    /// インフラエラー（Infrastructure 層から伝播）
    // #[from]: InfrastructureError → ApplicationError::Infrastructure
    #[error("Infrastructure error: {0}")]
    Infrastructure(#[from] InfrastructureError),

    /// 内部エラー（予期しないエラー）
    #[error("Internal error: {0}")]
    Internal(String),
}
```

### #[from] による自動変換

`#[from]` を使うと、`?` 演算子で自動変換されます。

```rust
impl CreateTaskHandler {
    /// タスク作成を実行
    /// #[from] による自動変換の動作例
    pub async fn handle(&self, request: CreateTaskRequest) -> Result<TaskDto, ApplicationError> {
        // ========================================
        // Domain 層の処理
        // ========================================
        // Task::new() は Result<Task, DomainError> を返す
        // ? 演算子: DomainError → ApplicationError::Domain に自動変換
        // #[from] DomainError が定義されているため
        let task = Task::new(request.title, request.description)?;

        // ========================================
        // トランザクション開始
        // ========================================
        // begin() は sqlx::Error を返す可能性あり
        // sqlx::Error には #[from] がないため、map_err で手動変換
        let mut tx = self.writer_pool.begin().await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        // ========================================
        // Infrastructure 層の処理
        // ========================================
        // create() は Result<(), InfrastructureError> を返す
        // ? 演算子: InfrastructureError → ApplicationError::Infrastructure
        // #[from] InfrastructureError が定義されているため
        TaskWriteOperations::create(&mut *tx, &task).await?;

        // コミット（手動変換）
        tx.commit().await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        // DTO に変換して返却
        Ok(TaskDto::from(task))
    }
}
```

---

## ApiError

HTTP レスポンスに変換するためのエラー型です。

```rust
use axum::{
    Json,
    http::StatusCode,
    // IntoResponse: Axum のレスポンス変換トレイト
    // Response: HTTP レスポンス型
    response::{IntoResponse, Response},
};
// json!: JSON オブジェクトを簡潔に生成するマクロ
use serde_json::json;

/// APIエラー（Presentation 層）
/// HTTP ステータスコードとメッセージを保持
// Error トレイトは不要（HTTP レスポンスに変換するだけ）
#[derive(Debug)]
pub struct ApiError {
    /// HTTP ステータスコード（400, 404, 500 など）
    pub status: StatusCode,
    /// クライアントに返すエラーメッセージ
    pub message: String,
}

impl ApiError {
    /// 400 Bad Request を生成
    // impl Into<String>: &str でも String でも受け付ける
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self { status: StatusCode::BAD_REQUEST, message: message.into() }
    }

    /// 404 Not Found を生成
    pub fn not_found(message: impl Into<String>) -> Self {
        Self { status: StatusCode::NOT_FOUND, message: message.into() }
    }

    /// 500 Internal Server Error を生成
    pub fn internal(message: impl Into<String>) -> Self {
        Self { status: StatusCode::INTERNAL_SERVER_ERROR, message: message.into() }
    }
}

/// Axum の IntoResponse トレイトを実装
/// これにより ApiError をハンドラーから直接返せる
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        // JSON レスポンスボディを構築
        let body = json!({
            "error": {
                "code": self.status.as_u16(),  // 数値として返す
                "message": self.message,
            }
        });

        // (StatusCode, Json<T>) → Response に変換
        (self.status, Json(body)).into_response()
    }
}
```

### ApplicationError → ApiError 変換

```rust
/// ApplicationError → ApiError の変換
/// エラーの種類に応じて適切な HTTP ステータスコードにマッピング
impl From<ApplicationError> for ApiError {
    fn from(err: ApplicationError) -> Self {
        match err {
            // ========================================
            // クライアントエラー（詳細を返す）
            // ========================================
            // バリデーションエラー → 400 Bad Request
            ApplicationError::Validation(msg) => ApiError::bad_request(msg),
            // リソース未検出 → 404 Not Found
            ApplicationError::NotFound(msg) => ApiError::not_found(msg),

            // ========================================
            // ドメインエラー（種類に応じて分岐）
            // ========================================
            ApplicationError::Domain(e) => match e {
                // バリデーション違反 → 400
                DomainError::Validation(msg) => ApiError::bad_request(msg),
                // エンティティ未検出 → 404
                DomainError::NotFound { entity, id } => {
                    ApiError::not_found(format!("{entity} with id {id} not found"))
                }
                // 不正な状態遷移 → 422 Unprocessable Entity
                DomainError::InvalidStateTransition { from, to } => {
                    ApiError::unprocessable_entity(format!(
                        "Invalid state transition: {from} -> {to}"
                    ))
                }
                // ========================================
                // 内部エラー（詳細を隠蔽）
                // ========================================
                // キューエラー: ログに記録、外部には汎用メッセージ
                DomainError::Queue(msg) => {
                    tracing::error!(error = %msg, "Queue error");
                    ApiError::internal("Internal server error")
                }
                // ストレージエラー: 同様に隠蔽
                DomainError::Storage(msg) => {
                    tracing::error!(error = %msg, "Storage error");
                    ApiError::internal("Internal server error")
                }
            },

            // ========================================
            // インフラエラー（詳細を隠蔽）
            // ========================================
            // DB、キュー、ストレージのエラー詳細は外部に漏らさない
            ApplicationError::Infrastructure(e) => {
                // 構造化ログで詳細を記録（運用者向け）
                tracing::error!(error = %e, "Infrastructure error");
                // クライアントには汎用メッセージのみ
                ApiError::internal("Internal server error")
            }

            // その他の内部エラー
            ApplicationError::Internal(msg) => {
                tracing::error!(error = %msg, "Internal error");
                ApiError::internal("Internal server error")
            }
        }
    }
}
```

### 情報隠蔽のポイント

| エラー種別       | HTTP ステータス   | レスポンスメッセージ                      |
| ---------------- | ----------------- | ----------------------------------------- |
| Validation       | 400 Bad Request   | 詳細を返す                                |
| NotFound         | 404 Not Found     | 詳細を返す                                |
| InvalidState     | 422 Unprocessable | 詳細を返す                                |
| Queue/Storage/DB | 500 Internal      | "Internal server error"（詳細はログのみ） |

---

## ポイズンメッセージとは

何度処理しても失敗するメッセージを「ポイズンメッセージ」と呼びます。以下の図は、ポイズンメッセージが発生した場合の無限ループを示しています。Worker がメッセージを受信して処理を試みますが、毎回失敗します。`delete` を呼び出さないため、Visibility Timeout 経過後にメッセージは再び可視状態に戻り、同じ Worker または別の Worker が再度取得します。この無限ループはシステムリソースを浪費し、正常なメッセージの処理を遅延させるため、DLQ による隔離が必要です。

```mermaid
sequenceDiagram
    autonumber
    participant Q as Queue
    participant W as Worker

    loop 無限ループ
        W->>Q: receive
        activate W
        Q-->>W: message
        Note right of W: 処理失敗
        Note right of W: delete しない
        deactivate W
        Note over Q: Visibility Timeout 経過
        Note over Q: 再び可視状態
    end
```

### ポイズンメッセージの原因

| 原因       | 例                                    |
| ---------- | ------------------------------------- |
| データ不正 | JSON パースエラー、必須フィールド欠損 |
| 外部依存   | 存在しないファイル、無効な参照 ID     |
| バグ       | 特定条件でクラッシュするコード        |

---

## Dead Letter Queue（DLQ）

DLQ は、処理に失敗したメッセージを隔離するためのキューです。以下の図は、リトライ回数に基づいてメッセージを DLQ に移動する判定フローを示しています。

```mermaid
flowchart TD
    D[receive] -->|check| C{receive_count}
    C -->|MAX 未満| P[process]
    P -->|成功| DEL[delete]
    P -->|失敗| RQ["再キュー<br/>(自動)"]

    C -->|MAX 以上| DLQ[DLQ に移動]
```

### AWS SQS の DLQ 設定

AWS SQS では、DLQ はキューの設定として定義します。

```json
{
  "QueueName": "task-queue",
  "RedrivePolicy": {
    "deadLetterTargetArn": "arn:aws:sqs:ap-northeast-1:xxx:task-queue-dlq",
    "maxReceiveCount": 3
  }
}
```

| 設定                | 説明                          |
| ------------------- | ----------------------------- |
| deadLetterTargetArn | DLQ の ARN                    |
| maxReceiveCount     | この回数を超えると DLQ に移動 |

---

## Worker のリトライ処理

### QueuePoller 実装

```rust
/// キューポーラー
/// Queue からメッセージを取得し、Processor に振り分ける
pub struct QueuePoller {
    /// キューリポジトリ（トレイトオブジェクト）
    /// Arc: 複数スレッドで共有
    /// dyn: 実行時にプロバイダー（AWS/Azure）を決定
    queue: Arc<dyn QueueRepository>,
    /// プロセッサ登録簿（メッセージタイプ → Processor のマッピング）
    processor_registry: ProcessorRegistry,
    /// Worker 設定（リトライ回数、バッチサイズなど）
    config: WorkerConfig,
}

impl QueuePoller {
    /// ポーリングを開始する（無限ループ）
    pub async fn run(&self) -> anyhow::Result<()> {
        // 指数バックオフを初期化
        // メッセージがない場合に待機時間を増加させる
        let mut backoff = ExponentialBackoff::new(
            self.config.base_delay_ms,   // 初期: 100ms
            self.config.max_delay_ms,    // 最大: 30s
        );

        // 起動ログ（構造化ログ）
        tracing::info!(
            batch_size = self.config.batch_size,
            max_retries = self.config.max_retries,
            "Starting queue polling"
        );

        // ========================================
        // メインポーリングループ
        // ========================================
        loop {
            match self.queue.receive(self.config.batch_size).await {
                // ----------------------------------------
                // メッセージなし → バックオフ増加
                // ----------------------------------------
                Ok(messages) if messages.is_empty() => {
                    let delay = backoff.next_delay();
                    tracing::debug!(delay_ms = delay.as_millis(), "No messages");
                    tokio::time::sleep(delay).await;
                }
                // ----------------------------------------
                // メッセージあり → 処理してバックオフリセット
                // ----------------------------------------
                Ok(messages) => {
                    // メッセージがあれば即座に次のポーリングへ
                    backoff.reset();

                    // 各メッセージを順番に処理
                    for message in messages {
                        if let Err(e) = self.process_message(message).await {
                            // エラーはログに記録、ループは継続
                            tracing::error!(error = %e, "Failed to process");
                        }
                    }
                }
                // ----------------------------------------
                // 受信エラー → バックオフして再試行
                // ----------------------------------------
                Err(e) => {
                    tracing::error!(error = %e, "Failed to receive");
                    let delay = backoff.next_delay();
                    tokio::time::sleep(delay).await;
                }
            }
        }
    }
}
```

### メッセージ処理と DLQ 移動

```rust
impl QueuePoller {
    /// メッセージを処理する
    /// リトライ回数に応じて DLQ 移動または処理を実行
    async fn process_message(&self, message: QueueMessage) -> anyhow::Result<()> {
        // メッセージ ID を取得（ログ用）
        let message_id = message.message_id.clone().unwrap_or_default();
        // receipt_handle: メッセージを削除するためのハンドル
        let receipt_handle = message.receipt_handle.clone();

        // 処理開始ログ（構造化ログ）
        tracing::info!(
            message_id = %message_id,
            message_type = ?message.message_type,
            receive_count = message.receive_count,
            "Processing message"
        );

        // ========================================
        // 最大リトライ回数チェック
        // ========================================
        // receive_count: SQS が自動的にカウント
        // max_retries 超過 → ポイズンメッセージとして DLQ へ
        if message.receive_count > self.config.max_retries {
            tracing::warn!(
                message_id = %message_id,
                receive_count = message.receive_count,
                "Message exceeded max retries, will be moved to DLQ"
            );
            // SQS の場合: 削除せずに return すると自動的に DLQ へ移動
            // ここでは明示的に削除してログに記録
            if let Some(handle) = &receipt_handle {
                self.queue.delete(handle).await?;
            }
            // 正常終了（DLQ 移動は想定内の動作）
            return Ok(());
        }

        // ========================================
        // プロセッサで処理
        // ========================================
        // ProcessorRegistry がメッセージタイプに応じた Processor を選択
        match self.processor_registry.process(&message).await {
            Ok(()) => {
                // 成功 → メッセージを削除（再処理防止）
                if let Some(handle) = &receipt_handle {
                    self.queue.delete(handle).await?;
                }
                tracing::info!(message_id = %message_id, "Processed successfully");
            }
            Err(e) => {
                // ========================================
                // 失敗 → 削除しない
                // ========================================
                // Visibility Timeout 経過後に自動的に再キュー
                // receive_count が増加し、次回リトライ
                tracing::error!(
                    message_id = %message_id,
                    error = %e,
                    "Processing failed, will retry"
                );
                // 注意: ここで Err を返さない（上位でエラーログ済み）
            }
        }

        Ok(())
    }
}
```

---

## エラーハンドリングのフロー

Worker のエラーハンドリングは明確なフローに従います。以下の図は、メッセージ受信から処理完了または DLQ 移動までの判定ロジックを示しています。まず `receive_count` を確認し、最大リトライ回数を超えていれば DLQ に移動してポイズンメッセージを隔離します。リトライ回数が範囲内であれば処理を実行し、成功すればメッセージを削除、失敗すればエラーログを出力して削除せずに終了します。削除しなかったメッセージは Visibility Timeout 経過後に自動的に再キューされ、次回の処理機会を得ます。

```mermaid
flowchart TD
    M[メッセージ受信] -->|check| RC{receive_count<br/>チェック}
    RC -->|MAX 以上| DLQ[DLQ に移動]

    RC -->|MAX 未満| P[処理実行]
    P -->|成功| DEL[delete]
    P -->|失敗| LOG[エラーログ]
    LOG -->|visibility timeout| RQ["再キュー<br/>(自動)"]
```

---

## 設定ファイル

### Worker 設定

| 設定ファイル              | 用途                                   |
| ------------------------- | -------------------------------------- |
| `config/local.yaml`       | LocalStack（AWS エミュレーター）使用時 |
| `config/local-azure.yaml` | Azurite（Azure エミュレーター）使用時  |

```yaml
# config/local.yaml または config/local-azure.yaml
worker:
  max_concurrent: 10       # 最大同時実行数
  max_retries: 3           # 最大リトライ回数
  visibility_timeout_secs: 300  # Visibility Timeout
  base_delay_ms: 100       # ベース待機時間
  max_delay_ms: 30000      # 最大待機時間
  batch_size: 10           # バッチサイズ
```

### リトライのタイムライン

```
receive 1 → 処理失敗 → Visibility Timeout（5分）経過
              ↓
receive 2 → 処理失敗 → Visibility Timeout 経過
              ↓
receive 3 → 処理失敗 → Visibility Timeout 経過
              ↓
receive 4 → max_retries 超過 → DLQ 移動
```

---

## エラー時のステータス更新

TaskProcessor でエラー時にステータスを `failed` に更新します。

```rust
impl TaskProcessor {
    /// タスクを処理する
    /// 成功: completed、失敗: failed にステータスを更新
    pub async fn process(&self, task_id: &TaskId) -> Result<(), ApplicationError> {
        // ========================================
        // 1. ステータスを processing に更新
        // ========================================
        // DB からタスクを取得
        let mut task = self.get_task(task_id).await?;
        // pending → processing に遷移
        task.start_processing()?;
        // DB に保存
        self.update_task(&task).await?;

        // ========================================
        // 2. 処理を実行
        // ========================================
        match self.execute_task(&task).await {
            Ok(result) => {
                // ----------------------------------------
                // 成功 → completed に更新
                // ----------------------------------------
                task.complete()?;
                self.update_task(&task).await?;
                Ok(())
            }
            Err(e) => {
                // ----------------------------------------
                // 失敗 → failed に更新
                // ----------------------------------------
                // エラーメッセージを task に記録
                task.fail(e.to_string())?;
                self.update_task(&task).await?;

                // エラーを再スロー
                // これにより QueuePoller が delete しない → リトライ
                Err(e)
            }
        }
    }
}
```

---

## DLQ の運用

### DLQ メッセージの確認

```bash
# AWS SQS の場合（LocalStack 4.0 サブドメイン形式）
# 環境変数を設定しておくと便利
export AWS_ENDPOINT_URL=http://localhost:4566
export TASK_DLQ_URL=http://sqs.ap-northeast-1.localhost.localstack.cloud:4566/000000000000/task-queue-dlq
export TASK_QUEUE_URL=http://sqs.ap-northeast-1.localhost.localstack.cloud:4566/000000000000/task-queue

aws sqs receive-message \
  --queue-url $TASK_DLQ_URL \
  --endpoint-url $AWS_ENDPOINT_URL \
  --max-number-of-messages 10
```

### 再処理フロー

1. DLQ からメッセージを確認
2. 原因を調査・修正
3. メッセージを元のキューに再送信
4. DLQ からメッセージを削除

```bash
# 1. DLQ からメッセージ取得
MSG=$(aws sqs receive-message \
  --queue-url $TASK_DLQ_URL \
  --endpoint-url $AWS_ENDPOINT_URL)

# 2. 元のキューに再送信
aws sqs send-message \
  --queue-url $TASK_QUEUE_URL \
  --endpoint-url $AWS_ENDPOINT_URL \
  --message-body "$MSG"

# 3. DLQ から削除
aws sqs delete-message \
  --queue-url $TASK_DLQ_URL \
  --endpoint-url $AWS_ENDPOINT_URL \
  --receipt-handle "$RECEIPT_HANDLE"
```

---

## DLQ 運用ワークフロー

### 監視と検知

本番環境では DLQ のメッセージ数を監視し、アラートを設定します。

```bash
# SQS DLQ のメッセージ数を監視
aws sqs get-queue-attributes \
  --queue-url $TASK_DLQ_URL \
  --attribute-names ApproximateNumberOfMessages
```

### 復旧フロー

DLQ にメッセージが蓄積した場合の復旧フローを以下に示します。

```mermaid
flowchart TB
    A[DLQ にメッセージ検出] --> B{原因調査}
    B -->|バグ| C[コード修正]
    B -->|一時障害| D[メッセージ再送]
    C --> E[デプロイ]
    E --> D
    D --> F[元のキューに移動]
    F --> G[処理確認]
```

### 手動復旧コマンド

```bash
# 1. DLQ からメッセージを取得
aws sqs receive-message \
  --queue-url $TASK_DLQ_URL \
  --endpoint-url $AWS_ENDPOINT_URL

# 2. 元のキューに再送信
aws sqs send-message \
  --queue-url $TASK_QUEUE_URL \
  --endpoint-url $AWS_ENDPOINT_URL \
  --message-body "$MESSAGE_BODY"

# 3. DLQ から削除
aws sqs delete-message \
  --queue-url $TASK_DLQ_URL \
  --endpoint-url $AWS_ENDPOINT_URL \
  --receipt-handle "$RECEIPT_HANDLE"
```

> **Note**: 大量のメッセージを復旧する場合は、AWS CLI のバッチ処理や
> スクリプトを使用して効率化してください。

---

## まとめ

| レイヤー       | エラー型            | 役割                       |
| -------------- | ------------------- | -------------------------- |
| Domain         | DomainError         | ビジネスルール違反         |
| Infrastructure | InfrastructureError | 外部サービスエラー         |
| Application    | ApplicationError    | ユースケースエラー（集約） |
| Presentation   | ApiError            | HTTP レスポンス変換        |

### エラーハンドリングのポイント

| 項目     | 実装                                                   |
| -------- | ------------------------------------------------------ |
| 変換     | `#[from]` で自動変換                                   |
| 情報隠蔽 | 内部エラーはログのみ、外部には "Internal server error" |
| DLQ      | max_retries 超過で移動                                 |
| リトライ | 削除しないことで自動リトライ                           |

---

## 関連ドキュメント

### 外部リソース

- [thiserror クレート](https://docs.rs/thiserror/latest/thiserror/)
- [AWS SQS Dead Letter Queue](https://docs.aws.amazon.com/AWSSimpleQueueService/latest/SQSDeveloperGuide/sqs-dead-letter-queues.html)
- [Azure Queue Storage Poison Messages](https://learn.microsoft.com/en-us/azure/storage/queues/storage-queues-poison-messages)

---

**Next →** Chapter 12: おわりに
