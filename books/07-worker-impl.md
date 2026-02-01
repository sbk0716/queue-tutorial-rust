# Worker の実装

**目的**: Queue からメッセージを取得して処理する Worker を実装する
**対象**: ポーリングループとプロセッサーパターンを学びたい開発者

---

> 📍 **Step 1 / 3**: Queue + PostgreSQL（基礎）
>
> 本Chapterは、シンプルなキューシステムを構築する Step 1 の一部です。
> Step 1 で構築するシステム: `API → PostgreSQL → Queue → Worker → PostgreSQL 更新`

---

## Worker の役割

Worker は Queue を常時監視し、新しいメッセージが投入されると自動的に取得して処理を行うバックグラウンドプロセスです。API がメッセージを投入した後、Worker が非同期で処理を引き継ぐことで、ユーザーは処理完了を待たずに即座にレスポンスを受け取れます。

以下の図は、Worker 内部のコンポーネント間の連携を示しています。QueuePoller が定期的にキューをポーリングし、メッセージを受信すると ProcessorRegistry に処理を委譲します。ProcessorRegistry は MessageType に応じて適切な Processor を選択し、CQRS Handler 経由で PostgreSQL のステータスを更新します。処理成功後にメッセージを削除することで、重複処理を防いでいます。

```mermaid
flowchart LR
    subgraph Worker
        PL[QueuePoller]
        PR[ProcessorRegistry]
        P[Processor]
        H[CQRS Handler]
    end

    Q[(Queue)] -->|①receive| PL
    PL -->|②dispatch| PR
    PR -->|③process| P
    P -->|④execute| H
    H -->|⑤UPDATE| DB[(PostgreSQL)]
    P -->|⑥delete| Q
```

### 処理フローの詳細

| ステップ | 処理内容 | 説明                                       |
| -------- | -------- | ------------------------------------------ |
| ①        | receive  | Queue から未処理のメッセージを取得         |
| ②        | dispatch | ProcessorRegistry で適切なプロセッサを選択 |
| ③        | process  | プロセッサでメッセージを処理               |
| ④        | execute  | CQRS Handler 経由で DB を更新              |
| ⑤        | UPDATE   | PostgreSQL のステータスを更新              |
| ⑥        | delete   | 処理完了後、Queue からメッセージを削除     |

---

## アーキテクチャ

### コンポーネント構成

| コンポーネント    | 役割                                     |
| ----------------- | ---------------------------------------- |
| QueuePoller       | 指数バックオフ付きポーリング             |
| ProcessorRegistry | メッセージタイプに応じたプロセッサを管理 |
| MessageProcessor  | プロセッサのトレイト定義                 |
| TaskProcessor     | タスク処理の実装                         |
| FileProcessor     | ファイル処理の実装                       |

### なぜプロセッサーパターンを使うか

| 方式                 | メリット             | デメリット     |
| -------------------- | -------------------- | -------------- |
| **プロセッサー分離** | 拡張容易、テスト容易 | 初期実装コスト |
| 単一処理関数         | シンプル             | 条件分岐が増大 |

> **設計判断**: 複数の処理タイプ（Task, File）に対応するため、Strategy パターンを採用します。

### API と Worker の関係

Worker は API のエンドポイントを呼び出すのではなく、**同じ Application Layer（CQRS Handler）を共有**しています。

```
API Server (Presentation) ─────┐
                               ├─→ Application Layer (CQRS) ─→ Infrastructure ─→ DB
Worker Process (Presentation) ─┘
```

| コンポーネント       | API                                                     | Worker      |
| -------------------- | ------------------------------------------------------- | ----------- |
| Presentation Layer   | Axum Router                                             | QueuePoller |
| Application Layer    | 共有（CreateTaskHandler, UpdateTaskStatusHandler など） |             |
| Infrastructure Layer | 共有（TaskWriteOperations, QueueRepository など）       |             |
| DB 接続              | 直接接続                                                | 直接接続    |

この設計により:
- HTTP オーバーヘッドがない
- トランザクション管理が一貫している
- コードの再利用ができている

---

## 指数バックオフ

### なぜ指数バックオフか

| 方式               | CPU 使用率             | 応答性 |
| ------------------ | ---------------------- | ------ |
| 固定間隔           | 高い（空でも同頻度）   | 一定   |
| **指数バックオフ** | 低い（空時に自動減速） | 十分   |

> **設計判断**: キューが空の場合はポーリング頻度を下げ、リソースを節約します。Jitter（ランダム遅延）を加えることで、複数 Worker の競合を緩和します。

### 指数バックオフの実装

```rust
// std::time::Duration: 時間間隔を表す型（ミリ秒、秒などの単位を扱う）
use std::time::Duration;
// rand::Rng: 乱数生成のトレイト
// gen_range() メソッドを使用するために必要
use rand::Rng;

/// 指数バックオフ
/// キューが空の場合に待機時間を指数関数的に増加させるパターン
/// これにより、無駄なポーリングを減らしてリソースを節約する
pub struct ExponentialBackoff {
    // base_delay_ms: 初期待機時間（ミリ秒）
    // メッセージを受信した後、この値にリセットされる
    base_delay_ms: u64,
    // max_delay_ms: 最大待機時間（ミリ秒）
    // 待機時間がこの値を超えないように制限
    max_delay_ms: u64,
    // current_delay_ms: 現在の待機時間（ミリ秒）
    // 次回のポーリングまでの待機時間を保持
    current_delay_ms: u64,
}

// impl: 構造体にメソッドを実装するブロック
impl ExponentialBackoff {
    // pub fn new: コンストラクタ（Rust では慣例的に new という名前）
    // 初期遅延と最大遅延を引数に取る
    pub fn new(base_delay_ms: u64, max_delay_ms: u64) -> Self {
        // Self: 現在の型（ExponentialBackoff）のエイリアス
        Self {
            base_delay_ms,
            max_delay_ms,
            // 初期値は base_delay_ms と同じ
            current_delay_ms: base_delay_ms,
        }
    }

    /// 次の待機時間を取得し、遅延を増加させる
    // &mut self: 自身への可変参照（current_delay_ms を変更するため）
    pub fn next_delay(&mut self) -> Duration {
        // 現在の遅延時間を保存
        let delay = self.current_delay_ms;

        // ===== ジッター追加（±25%）=====
        // 複数の Worker が同時に起動した場合、全く同じタイミングで
        // ポーリングすることを避けるためのランダム遅延
        // thread_rng(): スレッドローカルな乱数生成器を取得
        // gen_range(0.75..1.25): 0.75 以上 1.25 未満の乱数を生成
        let jitter = rand::thread_rng().gen_range(0.75..1.25);
        // as f64: u64 を f64 に変換して浮動小数点演算
        // as u64: 結果を u64 に戻す
        let jittered_delay = (delay as f64 * jitter) as u64;

        // ===== 次回の遅延を倍増（上限まで）=====
        // min(): 2 つの値のうち小さい方を返す
        // これにより max_delay_ms を超えないように制限
        self.current_delay_ms = (self.current_delay_ms * 2).min(self.max_delay_ms);

        // Duration::from_millis: ミリ秒から Duration を作成
        Duration::from_millis(jittered_delay)
    }

    /// バックオフをリセット
    /// メッセージを正常に受信した後に呼び出す
    pub fn reset(&mut self) {
        // 待機時間を初期値に戻す
        self.current_delay_ms = self.base_delay_ms;
    }
}
```

### バックオフの動作

指数バックオフの重要なポイント：**ポーリング間隔は固定値ではなく、メッセージの有無によって動的に変化します。**

| 状況           | ポーリング間隔                                      |
| -------------- | --------------------------------------------------- |
| メッセージあり | **待機なし**（即座に次のポーリング）                |
| メッセージなし | 100ms → 200ms → 400ms → ... → 最大30s（徐々に増加） |

#### 具体的なタイムライン例

```
時刻        アクション              内部遅延    実際の待機
─────────────────────────────────────────────────────────
0:00.000    ポーリング①             100ms       -
            → メッセージなし
            → 待機                              ~100ms
0:00.100    ポーリング②             200ms       -
            → メッセージなし
            → 待機                              ~200ms
0:00.300    ポーリング③             400ms       -
            → メッセージなし
            → 待機                              ~400ms
    ...（遅延が倍増し続ける）...
0:30.000    ポーリング⑩             30s         -
            → メッセージなし
            → 待機                              ~30s（上限）
1:00.000    ポーリング⑪             30s         -
            → メッセージあり！
            → 処理実行
            → 内部遅延リセット       100ms       0ms ← 即座に次へ
1:00.050    ポーリング⑫             100ms       -
```

> **Note**: 実際の待機時間は ±25% のジッター（ランダム変動）が加わります。
> これにより複数 Worker が同時にポーリングすることを防ぎます。

#### フローチャート

以下の図は、ポーリングループの全体像を示しています。

- **メッセージあり**: 処理後、待機せずに即座に次のポーリングへ
- **メッセージなし**: ジッター付き待機 → 内部遅延を2倍に更新（上限30s）→ 次のポーリングへ

```mermaid
flowchart TB
    A[ポーリング開始] -->|キュー確認| B{メッセージ?}
    B -->|あり| C[処理実行]
    C -->|リセット| D[内部遅延 = 100ms]
    D -->|待機なし| B
    B -->|なし| E[ジッター適用]
    E -->|待機| F[スリープ]
    F -->|更新| G[内部遅延を2倍]
    G -->|次のループ| B
```

> **補足**: 内部遅延の更新時、30秒を超える場合は30秒で頭打ちになります（`min(遅延×2, 30s)`）。

---

## MessageProcessor トレイト

```rust
// async_trait: 非同期メソッドを持つトレイトを定義するためのマクロ
// Rust の trait では async fn を直接定義できないため、このクレートが必要
use async_trait::async_trait;
// domain クレートからキューメッセージのエンティティをインポート
use domain::entities::QueueMessage;

/// メッセージプロセッサトレイト
/// Strategy パターンの「Strategy」に相当
/// 各メッセージタイプ（Task, File）ごとに実装を作成する
// #[async_trait]: このマクロにより、トレイト内で async fn を使用可能にする
#[async_trait]
// Send + Sync: スレッド間で安全に共有・送信できることを保証
// - Send: 別スレッドに所有権を移動できる
// - Sync: 複数スレッドから参照できる
// Worker はマルチスレッドで動作するため必須
pub trait MessageProcessor: Send + Sync {
    /// メッセージを処理する
    /// 戻り値: anyhow::Result<()>
    /// - Ok(()): 処理成功（メッセージを削除）
    /// - Err: 処理失敗（メッセージを再キュー）
    async fn process(&self, message: &QueueMessage) -> anyhow::Result<()>;
}
```

### ProcessorRegistry

```rust
// HashMap: キーと値のペアを保持するハッシュマップ
// O(1) の平均計算量でキーからの検索が可能
use std::collections::HashMap;
// Arc: スレッドセーフな参照カウント型スマートポインタ
// 複数スレッドから同じプロセッサを安全に参照するために使用
use std::sync::Arc;
// MessageType: メッセージの種類を表す列挙型（TaskCreated, FileUploaded など）
use domain::entities::MessageType;

/// プロセッサレジストリ
/// Strategy パターンの「Context」に相当
/// メッセージタイプに応じて適切なプロセッサを選択・実行する
pub struct ProcessorRegistry {
    // processors: メッセージタイプからプロセッサへのマッピング
    // Arc<dyn MessageProcessor>: トレイトオブジェクト
    // - dyn: 動的ディスパッチ（実行時に実装を決定）
    // - Arc: 複数スレッドで共有可能
    processors: HashMap<MessageType, Arc<dyn MessageProcessor>>,
}

impl ProcessorRegistry {
    // pub fn new: コンストラクタ
    // 空のレジストリを作成
    pub fn new() -> Self {
        Self {
            // HashMap::new(): 空のハッシュマップを作成
            processors: HashMap::new(),
        }
    }

    /// プロセッサを登録する
    // &mut self: 可変参照（processors を変更するため）
    pub fn register(
        &mut self,
        message_type: MessageType,  // キー: メッセージタイプ
        processor: Arc<dyn MessageProcessor>,  // 値: プロセッサ
    ) {
        // insert(): キーと値のペアを挿入
        // 既存のキーがあれば上書きされる
        self.processors.insert(message_type, processor);
    }

    /// メッセージを処理する
    // &self: 不変参照（読み取りのみ）
    pub async fn process(&self, message: &QueueMessage) -> anyhow::Result<()> {
        // get(): キーに対応する値を Option で返す
        // &message.message_type: メッセージからタイプを取得
        let processor = self.processors
            .get(&message.message_type)
            // ok_or_else(): None の場合にエラーを生成
            // クロージャを使用することで、エラーメッセージを遅延評価
            .ok_or_else(|| {
                // anyhow!: anyhow クレートのエラー生成マクロ
                // {:?}: Debug フォーマットで出力
                anyhow::anyhow!("No processor for {:?}", message.message_type)
            })?;  // ?: エラーの場合は早期リターン

        // 見つかったプロセッサで処理を実行
        processor.process(message).await
    }
}
```

---

## QueuePoller の実装

```rust
// Arc: スレッドセーフな参照カウント型スマートポインタ
use std::sync::Arc;
// QueueRepository: キュー操作を抽象化したトレイト（domain 層で定義）
// SQS と Azure Queue の両方に対応するためのインターフェース
use domain::repositories::QueueRepository;
// WorkerConfig: Worker の設定（batch_size, max_retries など）
use shared::config::WorkerConfig;

/// キューポーラー
/// キューを定期的にポーリングし、メッセージを処理するメインコンポーネント
pub struct QueuePoller {
    // queue: キューリポジトリへの参照
    // Arc<dyn Trait>: トレイトオブジェクト
    // - dyn: 動的ディスパッチ（SQS または Azure Queue の実装を実行時に決定）
    queue: Arc<dyn QueueRepository>,
    // processor_registry: プロセッサレジストリ
    // メッセージタイプに応じたプロセッサを管理
    processor_registry: ProcessorRegistry,
    // config: Worker 設定
    config: WorkerConfig,
}

impl QueuePoller {
    // pub fn new: コンストラクタ
    pub fn new(
        queue: Arc<dyn QueueRepository>,
        processor_registry: ProcessorRegistry,
        config: WorkerConfig,
    ) -> Self {
        // フィールド名と変数名が同じ場合は省略記法が使える
        Self { queue, processor_registry, config }
    }

    /// ポーリングを開始する
    /// 無限ループでキューを監視し続ける
    // &self: 不変参照
    pub async fn run(&self) -> anyhow::Result<()> {
        // ===== 指数バックオフの初期化 =====
        // mut: backoff は next_delay() で内部状態が変わるため可変
        let mut backoff = ExponentialBackoff::new(
            self.config.base_delay_ms,   // 初期遅延（例: 100ms）
            self.config.max_delay_ms,     // 最大遅延（例: 30000ms）
        );

        // ===== 起動ログ =====
        // tracing::info!: 構造化ログを出力
        // key = value 形式でフィールドを追加できる
        tracing::info!(
            batch_size = self.config.batch_size,
            max_retries = self.config.max_retries,
            "Starting queue polling"
        );

        // ===== メインループ =====
        // loop: 無限ループ（Worker は常時稼働）
        loop {
            // キューからメッセージを受信（最大 batch_size 件）
            // .await: 非同期処理の完了を待つ
            match self.queue.receive(self.config.batch_size).await {
                // ===== パターン1: 空のメッセージ配列 =====
                // if messages.is_empty(): ガード条件
                // メッセージがない場合のみこのアームにマッチ
                Ok(messages) if messages.is_empty() => {
                    // メッセージなし → バックオフ増加
                    let delay = backoff.next_delay();
                    tracing::debug!(
                        delay_ms = delay.as_millis(),
                        "No messages, backing off"
                    );
                    // tokio::time::sleep: 非同期でスリープ
                    // スレッドをブロックせずに待機
                    tokio::time::sleep(delay).await;
                }
                // ===== パターン2: メッセージあり =====
                Ok(messages) => {
                    // メッセージあり → バックオフリセット
                    // 次回のポーリングは初期遅延で実行
                    backoff.reset();
                    tracing::debug!(count = messages.len(), "Received messages");

                    // 受信した各メッセージを順番に処理
                    for message in messages {
                        // if let Err(e): エラーの場合のみ処理
                        // Ok の場合は何もしない
                        if let Err(e) = self.process_message(message).await {
                            // %e: Display トレイトでフォーマット
                            tracing::error!(error = %e, "Failed to process");
                        }
                    }
                }
                // ===== パターン3: 受信エラー =====
                Err(e) => {
                    tracing::error!(error = %e, "Failed to receive");
                    // エラー時もバックオフを適用
                    let delay = backoff.next_delay();
                    tokio::time::sleep(delay).await;
                }
            }
        }
    }

    /// メッセージを処理する
    /// 単一メッセージの処理ロジック
    async fn process_message(
        &self,
        message: QueueMessage,  // 所有権を取得
    ) -> anyhow::Result<()> {
        // ===== メッセージ情報の取得 =====
        // clone(): 参照ではなくコピーを作成
        // unwrap_or_default(): None の場合はデフォルト値（空文字列）
        let message_id = message.message_id.clone().unwrap_or_default();
        // receipt_handle: メッセージを削除するために必要なハンドル
        let receipt_handle = message.receipt_handle.clone();

        // ===== 処理開始ログ =====
        tracing::info!(
            message_id = %message_id,  // %: Display フォーマット
            message_type = ?message.message_type,  // ?: Debug フォーマット
            receive_count = message.receive_count,  // 受信回数（リトライ回数）
            "Processing message"
        );

        // ===== 最大リトライ回数チェック =====
        // receive_count が max_retries を超えた場合、処理を諦める
        if message.receive_count > self.config.max_retries {
            tracing::warn!(
                message_id = %message_id,
                "Message exceeded max retries"
            );
            // メッセージを削除してDLQ（Dead Letter Queue）に移動させる
            // SQS/Azure Queue は設定によりDLQに自動転送する
            if let Some(handle) = &receipt_handle {
                self.queue.delete(handle).await?;
            }
            return Ok(());  // 早期リターン
        }

        // ===== プロセッサで処理 =====
        match self.processor_registry.process(&message).await {
            Ok(()) => {
                // ===== 処理成功 → メッセージ削除 =====
                // 削除しないと Visibility Timeout 後に再度受信される
                if let Some(handle) = &receipt_handle {
                    self.queue.delete(handle).await?;
                }
                tracing::info!(message_id = %message_id, "Processed successfully");
            }
            Err(e) => {
                // ===== 処理失敗 → 削除しない =====
                // 削除しないことで、Visibility Timeout 後に再キューされる
                // これにより自動リトライが実現される
                tracing::error!(
                    message_id = %message_id,
                    error = %e,
                    "Processing failed, will retry"
                );
            }
        }

        Ok(())
    }
}
```

---

## TaskProcessor の実装

```rust
// Arc: スレッドセーフな参照カウント型スマートポインタ
use std::sync::Arc;
// async_trait: 非同期メソッドを持つトレイトを実装するためのマクロ
use async_trait::async_trait;
// application クレートからコマンドハンドラーをインポート
// CQRS パターンの「Command」側
use application::commands::{UpdateTaskStatusHandler, UpdateTaskStatusRequest};
// キューメッセージのエンティティ
use domain::entities::QueueMessage;

/// タスクプロセッサ
/// MessageProcessor トレイトを実装し、タスク関連のメッセージを処理する
/// Strategy パターンの「ConcreteStrategy」に相当
pub struct TaskProcessor {
    // update_task_status_handler: ステータス更新用のコマンドハンドラー
    // Arc: 複数スレッドから共有されるため
    update_task_status_handler: Arc<UpdateTaskStatusHandler>,
}

impl TaskProcessor {
    // pub fn new: コンストラクタ
    // ハンドラーを依存性注入（DI）で受け取る
    pub fn new(handler: Arc<UpdateTaskStatusHandler>) -> Self {
        Self { update_task_status_handler: handler }
    }
}

// #[async_trait]: 非同期トレイトを実装するためのマクロ
#[async_trait]
// MessageProcessor トレイトを TaskProcessor に実装
impl MessageProcessor for TaskProcessor {
    // async fn process: トレイトで定義されたメソッドを実装
    // &QueueMessage: メッセージへの不変参照
    async fn process(&self, message: &QueueMessage) -> anyhow::Result<()> {
        // ===== 1. ペイロードからタスクIDを抽出 =====
        // extract_task_id(): メッセージの JSON ペイロードから task_id を取得
        // 戻り値: Option<TaskId>
        let task_id = message
            .extract_task_id()
            // ok_or_else(): None の場合にエラーを生成
            .ok_or_else(|| anyhow::anyhow!("Missing task_id"))?;

        tracing::info!(task_id = %task_id, "Processing task");

        // ===== 2. ステータスを processing に更新 =====
        // pending → processing への状態遷移
        let processing_request = UpdateTaskStatusRequest {
            // clone(): TaskId のコピーを作成
            // 後でまた task_id を使うため
            task_id: task_id.clone(),
            // to_string(): &str → String に変換
            status: "processing".to_string(),
        };
        // ハンドラーに処理を委譲
        // .await: 非同期処理の完了を待つ
        // ?: エラーの場合は早期リターン
        self.update_task_status_handler
            .handle(processing_request)
            .await?;

        // ===== 3. 実際の処理（ここでは単純にスリープ） =====
        // 本番環境では実際のビジネスロジックを実行
        // 例: 外部 API 呼び出し、ファイル変換、データ分析など
        tracing::debug!(task_id = %task_id, "Executing task...");
        // tokio::time::sleep: 非同期でスリープ（スレッドをブロックしない）
        // Duration::from_millis: ミリ秒から Duration を作成
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        // ===== 4. ステータスを completed に更新 =====
        // processing → completed への状態遷移
        let completed_request = UpdateTaskStatusRequest {
            task_id: task_id.clone(),
            status: "completed".to_string(),
        };
        self.update_task_status_handler
            .handle(completed_request)
            .await?;

        tracing::info!(task_id = %task_id, "Task completed");

        // Ok(()): 処理成功を示す
        // これにより QueuePoller がメッセージを削除する
        Ok(())
    }
}
```

---

## FileProcessor の実装

「Chapter 9: ストレージでファイル管理」で詳しく解説するファイル処理用の Processor です。
TaskProcessor と同様に `MessageProcessor` トレイトを実装します。

```rust
//! ファイルプロセッサ
//! Chapter 9: ストレージでファイル管理 で詳しく解説するファイル処理用のプロセッサ

// Arc: スレッドセーフな参照カウント型スマートポインタ
// 複数スレッドからハンドラーを共有するために使用
use std::sync::Arc;

// async_trait: 非同期メソッドを持つトレイトを実装するためのマクロ
use async_trait::async_trait;

// application クレートからコマンドハンドラーをインポート
// CQRS パターンの「Command」側
use application::commands::{UpdateFileStatusHandler, UpdateFileStatusRequest};
// キューメッセージのエンティティ
use domain::entities::QueueMessage;
// ストレージ操作を抽象化したトレイト
use domain::repositories::StorageRepository;

// 同一モジュールから MessageProcessor トレイトをインポート
use super::MessageProcessor;

/// ファイルプロセッサ
/// MessageProcessor トレイトを実装し、ファイル関連のメッセージを処理する
/// Strategy パターンの「ConcreteStrategy」に相当
pub struct FileProcessor {
    // update_file_status_handler: ステータス更新用のコマンドハンドラー
    // Arc: 複数スレッドから共有されるため
    update_file_status_handler: Arc<UpdateFileStatusHandler>,
    // storage: ストレージリポジトリ（S3/Azure Blob）
    // Arc<dyn Trait>: トレイトオブジェクトで抽象化
    storage: Arc<dyn StorageRepository>,
}

impl FileProcessor {
    // pub fn new: コンストラクタ
    // ハンドラーとストレージを依存性注入（DI）で受け取る
    pub fn new(
        update_file_status_handler: Arc<UpdateFileStatusHandler>,
        storage: Arc<dyn StorageRepository>,
    ) -> Self {
        // フィールド名と変数名が同じ場合は省略記法
        Self {
            update_file_status_handler,
            storage,
        }
    }
}

// #[async_trait]: 非同期トレイトを実装するためのマクロ
#[async_trait]
// MessageProcessor トレイトを FileProcessor に実装
impl MessageProcessor for FileProcessor {
    // async fn process: トレイトで定義されたメソッドを実装
    // &QueueMessage: メッセージへの不変参照
    async fn process(&self, message: &QueueMessage) -> anyhow::Result<()> {
        // ===== 1. ペイロードからファイルIDを抽出 =====
        // extract_file_id(): メッセージの JSON ペイロードから file_id を取得
        // 戻り値: Option<FileId>
        let file_id = message
            .extract_file_id()
            // ok_or_else(): None の場合にエラーを生成
            .ok_or_else(|| anyhow::anyhow!("Missing file_id in payload"))?;

        // 構造化ログで処理開始を記録
        tracing::info!(file_id = %file_id, "Processing file");

        // ===== 2. ステータスを processing に更新 =====
        // uploaded → processing への状態遷移
        let processing_request = UpdateFileStatusRequest {
            // clone(): FileId のコピーを作成（後でまた使うため）
            file_id: file_id.clone(),
            // to_string(): &str → String に変換
            status: "processing".to_string(),
            // error_message: エラーがないため None
            error_message: None,
        };
        // ハンドラーに処理を委譲
        // .await: 非同期処理の完了を待つ
        // ?: エラーの場合は早期リターン
        self.update_file_status_handler
            .handle(processing_request)
            .await?;

        // ===== 3. 実際のファイル処理（ここでは単純にスリープ） =====
        // 本番環境では実際のビジネスロジックを実行
        // 例: Storage からダウンロード → 画像リサイズ → 再アップロード
        tracing::debug!(file_id = %file_id, "Executing file processing...");
        // tokio::time::sleep: 非同期でスリープ（スレッドをブロックしない）
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        // ===== 4. ステータスを processed に更新 =====
        // processing → processed への状態遷移
        let completed_request = UpdateFileStatusRequest {
            file_id: file_id.clone(),
            status: "processed".to_string(),
            error_message: None,
        };
        self.update_file_status_handler
            .handle(completed_request)
            .await?;

        tracing::info!(file_id = %file_id, "File processing completed");

        // Ok(()): 処理成功を示す
        // これにより QueuePoller がメッセージを削除する
        Ok(())
    }
}
```

### ProcessorRegistry への登録

```rust
// crates/worker/src/main.rs より
registry.register(Box::new(FileProcessor::new(
    update_file_status_handler,
    storage,
)));
```

---

## メッセージ処理フロー

メッセージ処理の詳細なシーケンスを見てみましょう。以下の図は、QueuePoller がバッチでメッセージを受信し、各メッセージを順に処理する流れを示しています。ProcessorRegistry は MessageType に基づいて TaskProcessor を選択し、Processor は DB のステータスを `processing` → `completed` と段階的に更新します。すべての処理が成功した場合のみ、キューからメッセージを削除します。

```mermaid
sequenceDiagram
    autonumber
    participant Q as Queue
    participant W as QueuePoller
    participant R as ProcessorRegistry
    participant P as TaskProcessor
    participant DB as PostgreSQL

    W->>Q: receive(batch_size)
    Q-->>W: messages

    loop Each message
        W->>R: process(message)
        R->>P: process(message)
        activate P
        P->>DB: UPDATE status=processing
        DB-->>P: OK
        P->>P: Execute task logic
        P->>DB: UPDATE status=completed
        DB-->>P: OK
        P-->>R: Ok(())
        deactivate P
        R-->>W: Ok(())
        W->>Q: delete(receipt_handle)
    end
```

### 処理成功時

1. メッセージを receive
2. ProcessorRegistry でプロセッサを選択
3. プロセッサで処理実行
4. 成功したらメッセージを delete

### 処理失敗時

1. メッセージを receive
2. プロセッサで処理実行
3. 例外発生 → delete しない
4. Visibility Timeout 後に再キュー

---

## Worker 設定

```yaml
# config/local.yaml
worker:
  max_concurrent: 10        # 最大同時処理数
  max_retries: 3            # 最大リトライ回数
  visibility_timeout_secs: 300
  base_delay_ms: 100        # バックオフ初期値
  max_delay_ms: 30000       # バックオフ最大値（30秒）
  batch_size: 10            # 一度に取得するメッセージ数
```

| 設定値           | 影響                         |
| ---------------- | ---------------------------- |
| batch_size 小    | レイテンシ低、スループット低 |
| batch_size 大    | レイテンシ高、スループット高 |
| base_delay_ms 小 | 応答性高、リソース消費多     |
| max_delay_ms 大  | キュー空時のリソース消費少   |

---

## 動作確認

### 1. コンテナ起動

```bash
make up && make migrate
```

### 2. API と Worker 起動

```bash
# ターミナル1: API
cargo run -p api

# ターミナル2: Worker
cargo run -p worker
```

### 3. タスク作成

```bash
curl -X POST http://localhost:8000/tasks \
  -H "Content-Type: application/json" \
  -d '{"title": "Test Task", "description": "Testing worker"}'
```

### 4. Worker ログ確認

期待されるログ:

```
Starting queue polling
Processing message message_id="xxx" message_type=TaskCreated
Processing task task_id="xxx"
Executing task...
Task completed task_id="xxx"
Processed successfully message_id="xxx"
```

### 5. ステータス確認

```bash
# タスク一覧を取得してステータスを確認
curl http://localhost:8000/tasks

# 期待: status が "completed" になっている
```

---

## まとめ

| コンポーネント     | 役割                           |
| ------------------ | ------------------------------ |
| ExponentialBackoff | 指数バックオフ + ジッター      |
| QueuePoller        | ポーリングループ、リトライ管理 |
| ProcessorRegistry  | プロセッサの動的選択           |
| MessageProcessor   | プロセッサのトレイト           |
| TaskProcessor      | タスク処理の実装               |

---

## 関連ドキュメント

### 外部リソース

- [Tokio 公式](https://tokio.rs/)
- [Exponential Backoff](https://cloud.google.com/storage/docs/exponential-backoff)
- [async-trait クレート](https://docs.rs/async-trait/latest/async_trait/)

---

**Next →** Chapter 8: タスクシステムの完成
