# API から Queue へ投入

**目的**: Axum で REST API を作成し、CQRS パターンで Queue にメッセージを投入する
**対象**: Axum と CQRS を学びたい開発者

---

> 📍 **Step 1 / 3**: Queue + PostgreSQL（基礎）
>
> 本Chapterは、シンプルなキューシステムを構築する Step 1 の一部です。
> Step 1 で構築するシステム: `API → PostgreSQL → Queue → Worker → PostgreSQL 更新`

---

## 全体の流れ

タスク作成は複数のステップで構成されています。まず概要図で全体の流れを把握し、その後の詳細図でレイヤー構成を確認しましょう。

### 概要図

クライアントからの POST リクエストが Axum Router → CreateTaskHandler → PostgreSQL → Queue と流れる様子を示します。DB 操作はトランザクション内で実行され、Queue へのメッセージ送信はトランザクション外（コミット後）で行われます。

```mermaid
sequenceDiagram
    autonumber
    participant C as Client
    participant A as Axum Router
    participant H as CreateTaskHandler
    participant DB as PostgreSQL
    participant Q as Queue

    C->>A: POST /tasks
    activate A
    A->>H: handle(request)
    activate H

    rect rgba(0, 0, 0, 0.1)
        Note over H,DB: トランザクション内
        H->>DB: BEGIN
        DB-->>H: OK
        H->>DB: INSERT task
        DB-->>H: OK
        H->>DB: COMMIT
        DB-->>H: OK
    end

    Note over H,Q: トランザクション外
    H->>Q: send message
    Q-->>H: OK

    H-->>A: TaskDto
    deactivate H
    A-->>C: 201 Created
    deactivate A
```

### 詳細図（レイヤー構成）

概要図の Handler 内部を詳しく見てみましょう。実際の実装では、Handler は直接 DB に接続せず、Transaction と Infrastructure レイヤーの `TaskWriteOperations` を経由します。この構成により、DB 操作のロジックを分離し、テスト容易性と保守性を向上させています。

```mermaid
sequenceDiagram
    autonumber
    participant H as CreateTaskHandler
    participant Tx as Transaction
    participant Ops as TaskWriteOperations
    participant DB as PostgreSQL
    participant Q as QueueRepository

    Note over H: 1. バリデーション
    Note over H: 2. Task エンティティ作成

    rect rgba(0, 0, 0, 0.1)
        Note over H,DB: トランザクション内
        H->>Tx: pool.begin()
        Tx-->>H: Transaction

        H->>Ops: create(&mut tx, &task)
        activate Ops
        Ops->>DB: INSERT INTO tasks ...
        DB-->>Ops: OK
        Ops-->>H: Ok(())
        deactivate Ops

        H->>Tx: commit()
        Tx->>DB: COMMIT
        DB-->>Tx: OK
        Tx-->>H: Ok(())
    end

    Note over H,Q: トランザクション外

    H->>Q: send(TaskCreated)
    Q-->>H: OK

    Note over H: 3. TaskDto を返却
```

> **レイヤー詳細**: DB 操作のレイヤー構成（Generic Executor パターン）については「Chapter 5: CQRS とデータベース基礎」で解説しています。

> **エラー処理**: 本章ではハッピーパスのみを扱います。ロールバックや補償トランザクションについては「Chapter 10: 本番品質のトランザクション管理」と「Chapter 11: エラーハンドリングと DLQ」で詳しく解説します。

### 重要なポイント

この順序が重要です：

1. **トランザクション内**: DB に INSERT → COMMIT
2. **トランザクション外**: Queue に送信

DB コミット前にキューに送信すると、コミット失敗時に「DBにはないがキューにはある」孤立メッセージが発生するリスクがあります

### トランザクション管理の概要

本章では以下の順序でデータを処理します：

1. **データベースにタスクを保存**（トランザクション開始）
2. **トランザクションをコミット**
3. **キューにメッセージを送信**

この順序の理由：
- DB コミット前にキュー送信すると、DB 失敗時にキューだけにデータが残る
- CQRS と Generic Executor の詳細は「Chapter 5: CQRS とデータベース基礎」で解説済みです

**Note**: この段階ではハッピーパスのみに集中しています。
失敗時の補償処理は「Chapter 10: 本番品質のトランザクション管理」で解説します。

---

## アーキテクチャ

### レイヤー構成

| レイヤー       | クレート         | 役割                                  |
| -------------- | ---------------- | ------------------------------------- |
| Presentation   | `api`            | Axum Router、エンドポイント           |
| Application    | `application`    | CQRS ハンドラー、トランザクション管理 |
| Domain         | `domain`         | エンティティ、値オブジェクト、trait   |
| Infrastructure | `infrastructure` | DB、Queue、Storage 実装               |

### CQRS パターン

| 種別    | ハンドラー                           | DB 接続先 |
| ------- | ------------------------------------ | --------- |
| Command | CreateTask, UpdateStatus, DeleteTask | Writer    |
| Query   | GetTask, ListTasks                   | Reader    |

```
Client
  ↓ POST /tasks
Axum Router (api)
  ↓
CreateTaskHandler (application)
  ↓ トランザクション管理
TaskWriteOperations (infrastructure)
  ↓ SQL実行
PostgreSQL
```

---

## Axum Router の実装

### ルーター構成

```rust
// axum クレートから必要な型をインポート
// Router: ルーティングを定義する構造体
// routing: HTTP メソッドに対応する関数（delete, get, post, put）
use axum::{Router, routing::{delete, get, post, put}};

/// タスクルーター
/// AppState を型引数に取る Router を返す関数
/// AppState は後述する DI コンテナで、ハンドラーへの依存注入に使用
pub fn router() -> Router<AppState> {
    // Router::new() で空のルーターを作成し、メソッドチェーンでルートを追加
    Router::new()
        // POST /tasks → create_task 関数を呼び出し
        // post() は POST メソッドのみを受け付けるルートを作成
        .route("/tasks", post(create_task))
        // GET /tasks → list_tasks 関数を呼び出し
        .route("/tasks", get(list_tasks))
        // GET /tasks/{id} → get_task 関数を呼び出し
        // {id} はパスパラメータ（UUID形式のタスクID）
        .route("/tasks/{id}", get(get_task))
        // PUT /tasks/{id}/status → update_task_status 関数を呼び出し
        .route("/tasks/{id}/status", put(update_task_status))
        // DELETE /tasks/{id} → delete_task 関数を呼び出し
        .route("/tasks/{id}", delete(delete_task))
}
```

### エンドポイント実装

```rust
// axum の抽出器（Extractor）と HTTP 関連の型をインポート
// Json: リクエスト/レスポンスの JSON 変換を行う
// State: アプリケーション状態を抽出する
// StatusCode: HTTP ステータスコード（200, 201, 404 など）
use axum::{Json, extract::State, http::StatusCode};
// application クレートからリクエスト/レスポンスの型をインポート
use application::commands::CreateTaskRequest;
use application::dto::TaskDto;
// 同一クレート内の state モジュールから AppState をインポート
use crate::state::AppState;

/// POST /tasks - タスク作成
/// async fn: 非同期関数（Tokio ランタイムで実行される）
async fn create_task(
    // State(state): Axum の「抽出器」パターン
    // リクエストから AppState を自動的に取り出す
    // State<AppState> 型を分解して state 変数に束縛
    State(state): State<AppState>,
    // Json(request): リクエストボディを JSON としてパースし、
    // CreateTaskRequest 型にデシリアライズ（serde が自動変換）
    Json(request): Json<CreateTaskRequest>,
// 戻り値: Result 型で成功時は (StatusCode, Json<TaskDto>) のタプル、
// 失敗時は ApiError を返す
) -> Result<(StatusCode, Json<TaskDto>), ApiError> {
    // ハンドラーに処理を委譲
    // state から create_task_handler を取得し、handle メソッドを呼び出す
    // .await: 非同期処理の完了を待つ
    // ?: エラーが発生した場合は早期リターン（ApiError に自動変換）
    let task = state.create_task_handler.handle(request).await?;
    // 成功時: 201 Created ステータスと JSON 形式のタスクを返す
    Ok((StatusCode::CREATED, Json(task)))
}

/// GET /tasks - タスク一覧
async fn list_tasks(
    // State: AppState から依存オブジェクトを取得
    State(state): State<AppState>,
    // Query: URL クエリパラメータ（?limit=10&offset=0）を抽出
    // ListTasksParams 型にデシリアライズされる
    Query(params): Query<ListTasksParams>,
) -> Result<Json<TaskListDto>, ApiError> {
    // クエリパラメータからリクエストオブジェクトを構築
    let request = ListTasksRequest {
        // unwrap_or: Option が None の場合にデフォルト値を使用
        // offset が指定されていなければ 0（最初から）
        offset: params.offset.unwrap_or(0),
        // limit が指定されていなければ 20 件
        limit: params.limit.unwrap_or(20),
    };
    // ハンドラーに処理を委譲し、結果を待つ
    let tasks = state.list_tasks_handler.handle(request).await?;
    // JSON 形式でタスク一覧を返す（ステータスコードは自動的に 200 OK）
    Ok(Json(tasks))
}
```

---

## CQRS コマンドハンドラー

### CreateTaskHandler

```rust
// std::sync::Arc: スレッドセーフな参照カウント型スマートポインタ
// 複数スレッドから安全に共有できる（Axum はマルチスレッドで動作）
use std::sync::Arc;
// domain クレートからエンティティをインポート
use domain::entities::{QueueMessage, Task};
// QueueRepository: キュー操作を抽象化したトレイト（インターフェース）
use domain::repositories::QueueRepository;
// infrastructure クレートから DB 操作をインポート
use infrastructure::database::TaskWriteOperations;
// serde::Deserialize: JSON → Rust 構造体の変換を自動生成
use serde::Deserialize;
// sqlx::PgPool: PostgreSQL 接続プール（コネクションの再利用で高速化）
use sqlx::PgPool;
// validator::Validate: バリデーション機能を提供するトレイト
use validator::Validate;

/// タスク作成リクエスト
/// #[derive(...)]: コンパイラにコード自動生成を指示するマクロ
/// - Debug: デバッグ出力（{:?}）を可能にする
/// - Deserialize: JSON → 構造体の変換を自動生成
/// - Validate: バリデーションメソッドを自動生成
#[derive(Debug, Deserialize, Validate)]
pub struct CreateTaskRequest {
    // #[validate(...)]: フィールドのバリデーションルールを定義
    // length(min = 1, max = 255): 1文字以上255文字以下
    #[validate(length(min = 1, max = 255))]
    pub title: String,
    // Option<String>: 値があるかないかを表す型（null 許容）
    // Some("value") または None
    #[validate(length(max = 4096))]
    pub description: Option<String>,
}

/// タスク作成ハンドラー
/// CQRS パターンの「Command」を担当
pub struct CreateTaskHandler {
    // writer_pool: 書き込み用 DB 接続プール
    // Aurora などでは Writer エンドポイントに接続
    writer_pool: PgPool,
    // queue_repo: キューリポジトリへの参照
    // Arc<dyn Trait>: トレイトオブジェクト（多態性を実現）
    // - Arc: 複数スレッドで共有可能
    // - dyn: 動的ディスパッチ（実行時に実装を決定）
    queue_repo: Arc<dyn QueueRepository>,
}

// impl: 構造体にメソッドを実装するブロック
impl CreateTaskHandler {
    // pub fn new: コンストラクタ（Rust では慣例的に new という名前）
    pub fn new(
        writer_pool: PgPool,
        queue_repo: Arc<dyn QueueRepository>,
    ) -> Self {
        // Self: 現在の型（CreateTaskHandler）のエイリアス
        // フィールド名と変数名が同じ場合は省略記法が使える
        Self { writer_pool, queue_repo }
    }

    // pub async fn handle: 非同期のパブリックメソッド
    // &self: 自身への不変参照（借用）を受け取る
    pub async fn handle(
        &self,
        request: CreateTaskRequest,
    ) -> Result<TaskDto, ApplicationError> {
        // ===== 1. バリデーション =====
        // request.validate(): Validate トレイトのメソッドを呼び出し
        // 戻り値: Result<(), ValidationErrors>
        request.validate()
            // .map_err(): エラーを別の型に変換
            // |e| は クロージャ（無名関数）、e はエラー値
            .map_err(|e| ApplicationError::Validation(e.to_string()))?;
            // ?: エラーの場合は即座に return Err(...)

        // ===== 2. エンティティ作成 =====
        // Task::new: ドメインエンティティを生成
        // ビジネスルールのバリデーションもここで行う
        let task = Task::new(request.title, request.description)
            // ApplicationError::Domain: ドメインエラーをラップ
            .map_err(ApplicationError::Domain)?;

        // ===== 3. トランザクション開始 =====
        // self.writer_pool.begin(): トランザクションを開始
        // mut: tx は後で変更されるため可変（mutable）で宣言
        let mut tx = self.writer_pool.begin().await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        // ===== 4. DB保存（トランザクション内） =====
        // &mut *tx: Transaction を PgConnection に変換（Deref 経由）
        // *tx: スマートポインタを参照解除
        // &mut: 可変参照として渡す
        TaskWriteOperations::create(&mut *tx, &task).await?;

        // ===== 5. コミット =====
        // tx.commit(): トランザクションを確定
        // ここまでの変更が永続化される
        tx.commit().await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        // ===== 6. キューに送信（トランザクション外） =====
        // 重要: コミット後にキュー送信する理由
        // - コミット前に送信すると、コミット失敗時に孤立メッセージが発生
        // - キュー送信が失敗しても、DB にはデータが残るため復旧可能
        let message = QueueMessage::task_created(task.id());
        self.queue_repo.send(&message).await?;

        // tracing::info!: 構造化ログを出力
        // task_id = %task.id(): % は Display トレイトでフォーマット
        tracing::info!(task_id = %task.id(), "Task created");

        // ===== 7. DTO変換して返却 =====
        // TaskDto::from(task): エンティティを DTO に変換
        // From トレイトが実装されていれば into() も使える
        Ok(TaskDto::from(task))
    }
}
```

### なぜトランザクション外でキューに送信するか

| 順序 | 操作                       | 失敗時の対応                 |
| ---- | -------------------------- | ---------------------------- |
| 1-5  | DB保存（トランザクション） | ロールバックで整合性維持     |
| 6    | キュー送信                 | ログ出力のみ（DBに記録済み） |

> **設計判断**: キュー送信が失敗しても、DBにタスクが記録されているため、バッチ処理や手動復旧が可能です。逆に、キュー送信後にコミットが失敗すると、孤立したメッセージが発生します。

---

## アプリケーション状態（DI）

### AppState

```rust
// Arc: スレッドセーフな参照カウント型スマートポインタ
// 複数のリクエストハンドラーから同じハンドラーを共有するために使用
use std::sync::Arc;
// application クレートからコマンドハンドラーをインポート
// CQRS の「Command」側（データ変更操作）
use application::commands::{
    CreateTaskHandler,
    UpdateTaskStatusHandler,
    DeleteTaskHandler,
};
// CQRS の「Query」側（データ読み取り操作）
use application::queries::{GetTaskHandler, ListTasksHandler};
// infrastructure クレートから DB 接続プールをインポート
use infrastructure::database::DatabasePools;
// プロバイダー（キュー、ストレージなどの外部サービス）
use infrastructure::providers::Providers;

/// アプリケーション状態
/// Axum のリクエストハンドラーに依存性を注入するための構造体
/// いわゆる「DI コンテナ」の役割を果たす
///
/// #[derive(Clone)]: Clone トレイトを自動実装
/// Axum はリクエストごとに State をクローンするため必須
/// Arc を使用しているので、クローンしてもデータは共有される（参照カウントが増えるだけ）
#[derive(Clone)]
pub struct AppState {
    // ===== Task Command Handlers =====
    // データ変更操作用のハンドラー（Writer Pool を使用）
    // Arc<T>: T を複数スレッドで安全に共有
    pub create_task_handler: Arc<CreateTaskHandler>,
    pub update_task_status_handler: Arc<UpdateTaskStatusHandler>,
    pub delete_task_handler: Arc<DeleteTaskHandler>,
    // ===== Task Query Handlers =====
    // データ読み取り操作用のハンドラー（Reader Pool を使用）
    pub get_task_handler: Arc<GetTaskHandler>,
    pub list_tasks_handler: Arc<ListTasksHandler>,
}

impl AppState {
    // pub async fn new: 非同期のコンストラクタ
    // DB 接続プールとプロバイダーを受け取り、ハンドラーを初期化
    pub async fn new(
        db_pools: DatabasePools,  // Writer/Reader の DB 接続プール
        providers: Providers,      // キュー、ストレージなどのプロバイダー
    ) -> Result<Self> {
        // ===== Command Handlers（Writer Pool使用） =====
        // データ変更操作は Writer エンドポイント（プライマリ）に接続
        // .clone(): Arc の参照カウントを増やしてコピー（データは共有）
        let create_task_handler = Arc::new(CreateTaskHandler::new(
            db_pools.writer.clone(),   // Writer Pool のクローン
            providers.queue.clone(),   // キューリポジトリのクローン
        ));
        // Arc::new(): ヒープにデータを確保し、参照カウント付きポインタを返す
        let update_task_status_handler = Arc::new(
            UpdateTaskStatusHandler::new(db_pools.writer.clone())
        );
        let delete_task_handler = Arc::new(
            DeleteTaskHandler::new(db_pools.writer.clone())
        );

        // ===== Query Handlers（Reader Pool使用） =====
        // データ読み取り操作は Reader エンドポイント（レプリカ）に接続
        // 読み取り負荷を分散し、Writer の負荷を軽減
        let get_task_handler = Arc::new(
            GetTaskHandler::new(db_pools.reader.clone())
        );
        let list_tasks_handler = Arc::new(
            ListTasksHandler::new(db_pools.reader.clone())
        );

        // Ok(Self { ... }): 成功を表す Result を返す
        // フィールド名と変数名が同じ場合は省略記法
        Ok(Self {
            create_task_handler,
            update_task_status_handler,
            delete_task_handler,
            get_task_handler,
            list_tasks_handler,
        })
    }
}
```

### Writer/Reader 分離

| 操作                   | Pool        | Aurora での接続先     |
| ---------------------- | ----------- | --------------------- |
| Create, Update, Delete | Writer Pool | Writer エンドポイント |
| Get, List              | Reader Pool | Reader エンドポイント |

ローカル開発では同一エンドポイントを使用しますが、Aurora 等では分離することで読み取りスケーラビリティを向上させます。

---

## ミドルウェア構成

### ルーター構築

```rust
// axum クレートから Router とミドルウェア関連をインポート
use axum::{Router, middleware};
// tower_http: Tower ミドルウェアの HTTP 用拡張
// Tower: Rust の非同期サービス抽象化ライブラリ
// Axum は Tower 上に構築されているため、Tower ミドルウェアを直接使用可能
use tower_http::cors::CorsLayer;            // CORS（クロスオリジン）設定
use tower_http::limit::RequestBodyLimitLayer;  // リクエストボディサイズ制限
use tower_http::timeout::TimeoutLayer;      // リクエストタイムアウト
use tower_http::trace::TraceLayer;          // リクエスト/レスポンスのログ出力

/// ルーターを構築する関数
/// state: アプリケーション状態（DI コンテナ）
/// config: 設定（タイムアウト、ボディサイズ上限など）
pub fn create_router(state: AppState, config: &AppConfig) -> Router {
    // CORS レイヤーを構築（許可するオリジン、メソッド、ヘッダーを設定）
    let cors = build_cors_layer(&config.api.cors);
    // タイムアウトレイヤーを構築
    // リクエスト処理が指定秒数を超えた場合、408 Request Timeout を返す
    let timeout = TimeoutLayer::with_status_code(
        StatusCode::REQUEST_TIMEOUT,  // タイムアウト時のステータスコード
        Duration::from_secs(config.api.timeout_secs),  // 秒数を Duration に変換
    );
    // ボディサイズ制限レイヤーを構築
    // 大きすぎるリクエストを拒否し、DoS 攻撃を防ぐ
    let body_limit = RequestBodyLimitLayer::new(config.api.body_limit_bytes);

    // ルーターを構築（ビルダーパターン）
    Router::new()
        // .merge(): 別のルーターを結合
        // 各モジュールで定義したルーターを1つにまとめる
        .merge(health::router())  // GET /health
        .merge(tasks::router())   // /tasks 関連のエンドポイント
        .merge(files::router())   // /files 関連のエンドポイント
        // .layer(): ミドルウェアを追加
        // 重要: layer は追加した逆順で実行される（onion モデル）
        // つまり、最後に追加したものが最初に実行される
        //
        // リクエスト処理順序: cors → body_limit → timeout → trace → request_id
        // レスポンス処理順序: request_id → trace → timeout → body_limit → cors
        .layer(middleware::from_fn(request_id_middleware))  // リクエストIDを付与
        .layer(TraceLayer::new_for_http())  // リクエストログを出力
        .layer(timeout)      // タイムアウト処理
        .layer(body_limit)   // ボディサイズ制限
        .layer(cors)         // CORS ヘッダーを付与
        // .with_state(): AppState を Router に関連付け
        // エンドポイントから State<AppState> で取得可能になる
        .with_state(state)
}
```

### Tower ミドルウェア

| ミドルウェア          | 役割                   |
| --------------------- | ---------------------- |
| TraceLayer            | リクエストログ出力     |
| TimeoutLayer          | リクエストタイムアウト |
| RequestBodyLimitLayer | ボディサイズ制限       |
| CorsLayer             | CORS 設定              |

---

## API エンドポイント一覧

### タスク API

| メソッド | パス                 | 説明           |
| -------- | -------------------- | -------------- |
| POST     | `/tasks`             | タスク作成     |
| GET      | `/tasks`             | タスク一覧     |
| GET      | `/tasks/{id}`        | タスク取得     |
| PUT      | `/tasks/{id}/status` | ステータス更新 |
| DELETE   | `/tasks/{id}`        | タスク削除     |

### ステータス遷移

タスクは明確なステータス遷移を持ちます。以下の状態遷移図は、タスクが作成されてから完了または失敗するまでの流れを示しています。API で作成されたタスクは `pending` 状態で開始し、Worker がキューからメッセージを受信すると `processing` に遷移します。処理結果に応じて `completed` または `failed` に遷移し、これ以上の状態変更は許可されません。不正な遷移（例：`pending` から直接 `completed`）は DomainError として拒否されます。

```mermaid
stateDiagram-v2
    [*] --> pending: POST /tasks
    pending --> processing: Worker receives
    processing --> completed: Process success
    processing --> failed: Process error
    completed --> [*]
    failed --> [*]
```

| 現在のステータス | 許可される遷移先  |
| ---------------- | ----------------- |
| pending          | processing        |
| processing       | completed, failed |

---

## エラーハンドリング

### ApiError

```rust
// axum から HTTP 関連の型をインポート
// StatusCode: HTTP ステータスコード（200, 404, 500 など）
// IntoResponse: 任意の型を HTTP レスポンスに変換するトレイト
// Json: JSON 形式のレスポンスを生成
use axum::{http::StatusCode, response::IntoResponse, Json};
// serde_json::json!: JSON オブジェクトを簡潔に記述するマクロ
use serde_json::json;

/// API エラー型
/// pub enum: パブリックな列挙型（他の型を複数の選択肢で表現）
/// 各バリアントは String 型のメッセージを保持
pub enum ApiError {
    NotFound(String),      // 404: リソースが見つからない
    BadRequest(String),    // 400: リクエストが不正
    Validation(String),    // 422: バリデーションエラー
    Internal(String),      // 500: サーバー内部エラー
}

/// IntoResponse トレイトを実装
/// これにより、Result<T, ApiError> を直接返せるようになる
/// Axum がエラー時に自動的に into_response() を呼び出す
impl IntoResponse for ApiError {
    // self を消費（所有権を取得）して Response を返す
    fn into_response(self) -> Response {
        // match: パターンマッチング（switch 文の強化版）
        // self の種類に応じて (ステータスコード, メッセージ) のタプルを返す
        let (status, message) = match self {
            // Self: 現在の型（ApiError）のエイリアス
            // NotFound(msg): バリアント内の String を msg に束縛
            Self::NotFound(msg) => (StatusCode::NOT_FOUND, msg),           // 404
            Self::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),       // 400
            Self::Validation(msg) => (StatusCode::UNPROCESSABLE_ENTITY, msg), // 422
            Self::Internal(msg) => (StatusCode::INTERNAL_SERVER_ERROR, msg),  // 500
        };

        // json!マクロで JSON オブジェクトを構築
        // {
        //   "error": "Not Found",
        //   "message": "Task not found: xxx"
        // }
        let body = json!({
            // canonical_reason(): ステータスコードの標準的な理由フレーズを取得
            // 例: 404 → "Not Found", 500 → "Internal Server Error"
            // unwrap_or(): None の場合のデフォルト値
            "error": status.canonical_reason().unwrap_or("Error"),
            "message": message,
        });

        // (StatusCode, Json<T>) のタプルを Response に変換
        // Axum はこのタプルを自動的に HTTP レスポンスに変換
        // - ステータスコードをレスポンスに設定
        // - Content-Type: application/json を設定
        // - body を JSON 文字列に変換
        (status, Json(body)).into_response()
    }
}
```

### エラーレスポンス例

```json
{
  "error": "Not Found",
  "message": "Task not found: 550e8400-e29b-41d4-a716-446655440000"
}
```

---

## 動作確認

### タスク作成

```bash
curl -X POST http://localhost:8000/tasks \
  -H "Content-Type: application/json" \
  -d '{"title": "Sample Task", "description": "This is a sample task"}'
```

### 期待されるレスポンス

```json
{
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "title": "Sample Task",
  "description": "This is a sample task",
  "status": "pending",
  "retry_count": 0,
  "created_at": "2026-01-31T12:00:00Z",
  "updated_at": "2026-01-31T12:00:00Z"
}
```

### タスク一覧取得

```bash
curl "http://localhost:8000/tasks?limit=10&offset=0"
```

### タスク詳細取得

```bash
curl http://localhost:8000/tasks/550e8400-e29b-41d4-a716-446655440000
```

---

## まとめ

| コンポーネント    | 役割                                |
| ----------------- | ----------------------------------- |
| Axum Router       | HTTP エンドポイント定義             |
| AppState          | DI コンテナ、ハンドラー保持         |
| CreateTaskHandler | CQRS コマンド、トランザクション管理 |
| QueueRepository   | キュー操作の抽象化                  |
| Tower Middleware  | ログ、タイムアウト、CORS            |

---

## 関連ドキュメント

### 外部リソース

- [Axum 公式ドキュメント](https://docs.rs/axum/latest/axum/)
- [Tower HTTP](https://docs.rs/tower-http/latest/tower_http/)
- [validator クレート](https://docs.rs/validator/latest/validator/)

---

**Next →** Chapter 7: Worker の実装
