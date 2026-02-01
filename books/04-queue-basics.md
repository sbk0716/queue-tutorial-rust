# キューの基礎

**目的**: メッセージキューの基本概念と At-Least-Once 配信の仕組みを理解する
**対象**: メッセージキューの概念を学びたい開発者

---

> 📍 **Step 1 / 3**: Queue + PostgreSQL（基礎）
>
> 本Chapterは、シンプルなキューシステムを構築する Step 1 の一部です。
> Step 1 で構築するシステム: `API → PostgreSQL → Queue → Worker → PostgreSQL 更新`

---

## メッセージキューとは

メッセージキューは、Producer と Consumer の間でメッセージを非同期にやり取りするサービスです。

メッセージキューでは、Producer（API）がメッセージを送信し、Consumer（Worker）が受信して処理します。以下の図は、この基本的な流れを示しています。重要なのは、Consumer が処理完了後に明示的に `delete` を呼び出す点です。削除しなければメッセージは再キューされ、別の Consumer に配信されます。これにより At-Least-Once 配信が実現されています。

```mermaid
flowchart LR
    P[Producer<br/>API] -->|send| Q[(Queue)]
    Q -->|receive| C[Consumer<br/>Worker]
    C -->|delete| Q
```

### 主な特徴

| 特徴          | 説明                                  |
| ------------- | ------------------------------------- |
| 非同期        | Producer と Consumer が独立して動作   |
| At-Least-Once | メッセージは少なくとも 1 回配信される |
| スケーラブル  | 複数 Worker での並列処理が可能        |

### 本書で扱うキューサービス

| サービス                   | プロバイダー | 開発環境   |
| -------------------------- | ------------ | ---------- |
| SQS (Simple Queue Service) | AWS          | LocalStack |
| Queue Storage              | Azure        | Azurite    |

---

## メッセージのライフサイクル

メッセージはキュー内で複数の状態を持ちます。以下の状態遷移図は、メッセージが送信されてから削除されるまでのライフサイクルを示しています。`receive` でメッセージを取得すると不可視状態になり、他の Consumer から見えなくなります。処理が成功すれば `delete` で削除、失敗すれば Visibility Timeout 経過後に再び可視状態に戻り、リトライの機会が与えられます。

```mermaid
stateDiagram-v2
    [*] --> Visible: send
    Visible --> Invisible: receive
    Invisible --> Deleted: delete
    Invisible --> Visible: Visibility Timeout 経過
    Deleted --> [*]
```

### 状態の説明

| 状態      | 説明                                 |
| --------- | ------------------------------------ |
| Visible   | キューに存在し、receive 可能         |
| Invisible | 処理中（他の Consumer から見えない） |
| Deleted   | 削除済み                             |

---

## Visibility Timeout

### なぜ必要か

Visibility Timeout は「処理中」のメッセージが他の Worker に奪われることを防ぐ仕組みです。以下の図は、Worker A がメッセージを取得してから、正常完了またはタイムアウトした場合の動作を示しています。Worker A が処理中は Worker B には同じメッセージが見えません。Worker A が異常終了した場合でも、Visibility Timeout 経過後に Worker B がメッセージを取得してリトライできます。これにより、単一 Worker の障害がシステム全体に波及することを防いでいます。

```mermaid
sequenceDiagram
    autonumber
    participant Q as Queue
    participant A as Worker A
    participant B as Worker B

    A->>Q: receive
    activate A
    Note over Q: 不可視状態
    B--xQ: receive（見えない）

    alt 正常完了
        A->>Q: delete
        deactivate A
    else タイムアウト経過
        Note over Q: 可視状態に戻る
        B->>Q: receive
        activate B
        B->>Q: delete
        deactivate B
    end
```

### 設定の目安

| 処理時間 | 推奨 Timeout | 理由                    |
| -------- | ------------ | ----------------------- |
| 数秒     | 30秒         | 短時間処理のデフォルト  |
| 数分     | 5-10分       | 処理時間 × 2 + バッファ |

> **設計判断**: 短すぎると処理中に再キューされ二重処理が発生し、長すぎると障害復旧が遅れます。本書では 5 分（300 秒）を標準値として使用します。

---

## Receive Count（Dequeue Count）

Receive Count は、メッセージが取得された回数です。これにより、繰り返し失敗するメッセージを検出できます。

| receive_count | 意味                       |
| ------------- | -------------------------- |
| 1             | 初回取得                   |
| 2-5           | リトライ中                 |
| 5+            | ポイズンメッセージの可能性 |

> **ポイズンメッセージ**: 何度処理しても失敗するメッセージ。「Chapter 11: エラーハンドリングと DLQ」で Dead Letter Queue への移動方法を解説します。

---

## Rust での実装

### QueueRepository トレイト

本書では、AWS SQS と Azure Queue Storage を抽象化するトレイトを定義しています。

```rust
use async_trait::async_trait;

/// キューリポジトリ
#[async_trait]
pub trait QueueRepository: Send + Sync {
    /// メッセージを送信する
    async fn send(&self, message: &QueueMessage) -> Result<String, DomainError>;

    /// メッセージを受信する
    async fn receive(&self, max_messages: i32) -> Result<Vec<QueueMessage>, DomainError>;

    /// メッセージを削除する
    async fn delete(&self, receipt_handle: &str) -> Result<(), DomainError>;

    /// Visibility Timeout を延長する
    async fn change_visibility(
        &self,
        receipt_handle: &str,
        timeout_seconds: i32,
    ) -> Result<(), DomainError>;
}
```

### QueueMessage エンティティ

```rust
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// メッセージタイプ
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageType {
    TaskCreated,
    TaskProcess,
    FileUploaded,
    FileProcess,
}

/// キューメッセージ
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueMessage {
    /// メッセージID（キューから取得）
    pub message_id: Option<String>,
    /// 受信ハンドル（削除時に使用）
    pub receipt_handle: Option<String>,
    /// メッセージタイプ
    pub message_type: MessageType,
    /// ペイロード（JSON文字列）
    pub payload: String,
    /// 送信日時
    pub sent_at: DateTime<Utc>,
    /// 受信回数
    pub receive_count: u32,
}
```

### メッセージ生成のヘルパーメソッド

```rust
impl QueueMessage {
    /// タスク作成メッセージを生成
    pub fn task_created(task_id: &TaskId) -> Self {
        let payload = serde_json::json!({
            "task_id": task_id.to_string()
        });

        Self {
            message_id: None,
            receipt_handle: None,
            message_type: MessageType::TaskCreated,
            payload: payload.to_string(),
            sent_at: Utc::now(),
            receive_count: 0,
        }
    }

    /// ファイルアップロードメッセージを生成
    pub fn file_uploaded(file_id: &FileId) -> Self {
        let payload = serde_json::json!({
            "file_id": file_id.to_string()
        });

        Self {
            message_id: None,
            receipt_handle: None,
            message_type: MessageType::FileUploaded,
            payload: payload.to_string(),
            sent_at: Utc::now(),
            receive_count: 0,
        }
    }
}
```

---

## 基本操作パターン

### send / receive / delete

```rust
use domain::entities::QueueMessage;
use domain::repositories::QueueRepository;

async fn process_messages(
    queue: &impl QueueRepository,
) -> Result<(), DomainError> {
    // ============================================================
    // メッセージ送信（send）
    // ============================================================
    let message = QueueMessage::task_created(&task_id);
    let message_id = queue.send(&message).await?;
    tracing::info!(message_id = %message_id, "Message sent");

    // ============================================================
    // メッセージ受信（receive）
    // ============================================================
    // max_messages: 一度に取得する最大メッセージ数
    let messages = queue.receive(10).await?;

    for msg in messages {
        // msg.receive_count: 受信回数（リトライ判定に使用）
        tracing::info!(
            receive_count = msg.receive_count,
            "Processing message"
        );

        // メッセージを処理
        process(&msg).await?;

        // ============================================================
        // メッセージ削除（delete）
        // ============================================================
        // 処理成功時のみ削除を呼び出す
        // 削除しないと Visibility Timeout 後に再キューされる（自動リトライ）
        if let Some(receipt_handle) = &msg.receipt_handle {
            queue.delete(receipt_handle).await?;
        }
    }

    Ok(())
}
```

### Visibility Timeout の延長

長時間処理の場合、処理中に Visibility Timeout を延長できます。

```rust
async fn process_long_running(
    queue: &impl QueueRepository,
    msg: &QueueMessage,
) -> Result<(), DomainError> {
    // 処理開始
    let start = std::time::Instant::now();

    // 長時間処理のループ
    loop {
        // 処理の一部を実行
        if do_work_chunk().await? {
            break; // 完了
        }

        // 3分経過したら Visibility Timeout を延長
        if start.elapsed() > Duration::from_secs(180) {
            if let Some(receipt_handle) = &msg.receipt_handle {
                queue.change_visibility(receipt_handle, 300).await?;
            }
        }
    }

    Ok(())
}
```

---

## AWS SQS vs Azure Queue Storage

### 用語の対応

| 概念     | AWS SQS                 | Azure Queue Storage      |
| -------- | ----------------------- | ------------------------ |
| 送信     | SendMessage             | Put Message              |
| 受信     | ReceiveMessage          | Get Messages             |
| 削除     | DeleteMessage           | Delete Message           |
| 識別子   | Receipt Handle          | Message ID + Pop Receipt |
| 受信回数 | ApproximateReceiveCount | Dequeue Count            |

### 主な違い

| 項目             | AWS SQS        | Azure Queue Storage |
| ---------------- | -------------- | ------------------- |
| メッセージサイズ | 256KB          | 64KB                |
| Long Polling     | サポート       | 非サポート          |
| DLQ              | 標準機能       | 手動実装            |
| 料金モデル       | リクエスト課金 | ストレージ課金      |

> **本書のアプローチ**: `QueueRepository` トレイトで両者を抽象化し、設定ファイルの切り替えだけで AWS と Azure を切り替えられる設計にしています。

---

## Long Polling

### Short Polling vs Long Polling

メッセージの受信方法には 2 つのアプローチがあります。

```mermaid
sequenceDiagram
    participant W as Worker
    participant Q as Queue

    rect rgba(128, 128, 128, 0.1)
        Note over W,Q: Short Polling（非推奨）
        W->>Q: receive（wait=0）
        Q-->>W: 空の応答
        W->>Q: receive（wait=0）
        Q-->>W: 空の応答
        W->>Q: receive（wait=0）
        Q-->>W: メッセージあり
    end

    rect rgba(128, 128, 128, 0.1)
        Note over W,Q: Long Polling（推奨）
        W->>Q: receive（wait=20秒）
        Note over Q: メッセージ到着まで待機
        Q-->>W: メッセージあり
    end
```

| 方式          | 動作                   | 利点                         | 欠点                     |
| ------------- | ---------------------- | ---------------------------- | ------------------------ |
| Short Polling | 即座に応答を返す       | 遅延が少ない                 | 空のリクエストが大量発生 |
| Long Polling  | メッセージ到着まで待機 | リクエスト数削減、コスト削減 | 最大待機時間の設定が必要 |

### Long Polling の重要性

| 観点               | Short Polling          | Long Polling         |
| ------------------ | ---------------------- | -------------------- |
| API リクエスト数   | 非常に多い             | 少ない               |
| コスト（SQS）      | 高い（リクエスト課金） | 低い                 |
| CPU 使用率         | 高い（ループ処理）     | 低い（待機中は休止） |
| メッセージ検出遅延 | ポーリング間隔に依存   | ほぼリアルタイム     |

> **設計判断**: 本書では Long Polling を使用し、待機時間を 20 秒に設定しています。AWS SQS は最大 20 秒の Long Polling をサポートしています。

### 実装例

```rust
// Long Polling を使用したメッセージ受信
let messages = queue
    .receive_with_wait_time(
        10,  // max_messages
        20,  // wait_time_seconds（Long Polling）
    )
    .await?;
```

> **注意**: Azure Queue Storage は Long Polling をサポートしていません。Azure を使用する場合は、適切なポーリング間隔（例: 1-5 秒）を設定する必要があります。

---

## ベストプラクティス

### 1. メッセージは小さく

| 方式               | 推奨度 | 理由                     |
| ------------------ | ------ | ------------------------ |
| ID のみ渡す        | 推奨   | `{"task_id": "uuid"}`    |
| 大きなデータを含む | 非推奨 | メッセージサイズ上限あり |

```rust
// 良い例: IDのみ
let message = QueueMessage::task_created(&task_id);

// 悪い例: 大きなデータを含む
// let message = QueueMessage {
//     payload: large_json_data.to_string(), // NG
//     ...
// };
```

### 2. べき等性を確保

同じメッセージが複数回処理されても結果が変わらないように設計します。

```rust
/// べき等な処理の実装例
async fn process_task(
    task_id: &TaskId,
    pool: &PgPool,
) -> Result<(), DomainError> {
    // 処理済みかどうかを確認
    let task = TaskReadOperations::get_by_id(pool, task_id).await?;

    if task.status == TaskStatus::Completed {
        // 既に処理済みの場合は何もせずに終了
        tracing::info!(task_id = %task_id, "Task already completed");
        return Ok(());
    }

    // 実際の処理を実行
    do_process(task_id).await?;

    Ok(())
}
```

> **なぜべき等性が必要か**: At-Least-Once 配信では、ネットワーク障害等により同じメッセージが複数回配信される可能性があります。

### 3. 適切なリトライ戦略

```rust
/// Exponential Backoff でリトライ
pub struct ExponentialBackoff {
    current_delay_ms: u64,
    max_delay_ms: u64,
}

impl ExponentialBackoff {
    pub fn new(base_delay_ms: u64, max_delay_ms: u64) -> Self {
        Self {
            current_delay_ms: base_delay_ms,
            max_delay_ms,
        }
    }

    pub fn next_delay(&mut self) -> Duration {
        let jitter = rand::thread_rng().gen_range(0.75..1.25);
        let delay = (self.current_delay_ms as f64 * jitter) as u64;
        self.current_delay_ms = (self.current_delay_ms * 2).min(self.max_delay_ms);
        Duration::from_millis(delay)
    }

    pub fn reset(&mut self) {
        self.current_delay_ms = 100; // base_delay
    }
}
```

---

## まとめ

| 概念               | 説明                           |
| ------------------ | ------------------------------ |
| send               | メッセージをキューに追加       |
| receive            | メッセージを取得（不可視に）   |
| delete             | 処理完了後に削除               |
| Visibility Timeout | 処理中のメッセージを保護       |
| Receive Count      | リトライ回数の追跡             |
| QueueRepository    | AWS/Azure を抽象化するトレイト |

---

## 関連ドキュメント

### 外部リソース

- [AWS SQS ドキュメント](https://docs.aws.amazon.com/sqs/)
- [Azure Queue Storage の概要](https://learn.microsoft.com/ja-jp/azure/storage/queues/storage-queues-introduction)
- [Competing Consumers パターン](https://learn.microsoft.com/ja-jp/azure/architecture/patterns/competing-consumers)

---

**Next →** Chapter 5: CQRS とデータベース基礎
