# ストレージでファイル管理

**目的**: Storage を追加し、ファイルのアップロードと処理を実装する
**対象**: ファイル管理機能を学びたい開発者

---

> 🚀 **Step 2 / 3 開始**: Storage 追加
>
> Step 1 で構築した Queue システムに、ファイルストレージを追加します。
> これにより、実用的なファイル処理システムへと拡張されます。
>
> **Step 2 で構築するシステム:**
> `API → Storage → PostgreSQL → Queue → Worker → Storage 取得`

---

## Step 1 からの拡張

### これまでに構築したもの（Step 1）

```
API → PostgreSQL → Queue → Worker → PostgreSQL 更新
```

- タスクのメタデータ管理
- Queue による非同期メッセージング
- Worker によるバックグラウンド処理

### この Chapter で追加するもの（Step 2）

```
API → Storage → PostgreSQL → Queue → Worker → Storage取得
        ↑                                         ↑
      追加                                       追加
```

| 追加機能             | 説明                                       |
| -------------------- | ------------------------------------------ |
| ファイルアップロード | Storage（S3/Blob）にファイルを保存         |
| メタデータ管理       | PostgreSQL にファイル情報を記録            |
| ファイル処理         | Worker が Storage からダウンロードして処理 |

---

## オブジェクトストレージとは

オブジェクトストレージは、大量の非構造化データ（ファイル、画像、動画など）を格納するストレージサービスです。

### 用語

| AWS    | Azure        | 説明                             |
| ------ | ------------ | -------------------------------- |
| S3     | Blob Storage | サービス名                       |
| Bucket | Container    | オブジェクトをグループ化する単位 |
| Object | Blob         | 実際のファイル                   |

### なぜ Storage を使うのか

| 方式               | メリット                           | デメリット                 |
| ------------------ | ---------------------------------- | -------------------------- |
| **Storage**        | 大容量対応、低コスト、CDN 連携可能 | 別サービスへのアクセス必要 |
| Queue に直接含める | シンプル                           | 64KB/256KB 制限、コスト高  |
| データベースに保存 | トランザクション可能               | 大容量に不向き、高コスト   |

> **設計判断**: Queue のメッセージサイズ上限があるため、ファイル実体は Storage に保存し、Queue には `file_id` のみを渡す設計にしています。

---

## システム構成（Step 2）

Step 2 では、ファイル処理機能を追加します。以下の図は、ファイルアップロードから処理完了までの一連のフローを示しています。Client が multipart/form-data でファイルをアップロードすると、API はまず Storage にファイル実体を保存し、次に DB にメタデータを記録、最後に Queue にメッセージを投入します。Worker はメッセージを受信すると Storage からファイルをダウンロードして処理を実行し、結果を DB に反映します。Queue にはファイル ID のみを渡すため、メッセージサイズ制限を気にせず大容量ファイルを扱えます。

```mermaid
sequenceDiagram
    autonumber
    participant C as Client
    participant A as Axum Router
    participant H as UploadFileHandler
    participant S as Storage
    participant DB as PostgreSQL
    participant Q as Queue
    participant W as Worker
    participant U as UpdateFileStatusHandler

    C->>A: POST /files (multipart)
    activate A
    A->>H: handle(request)
    activate H
    H->>S: upload(file)
    S-->>H: storage_key
    H->>DB: INSERT file metadata
    DB-->>H: OK
    H->>Q: send FileUploaded
    Q-->>H: OK
    H-->>A: FileDto
    deactivate H
    A-->>C: 201 Created
    deactivate A

    Note over Q,W: ポーリング

    W->>Q: receive
    activate W
    Q-->>W: FileUploaded
    W->>U: handle(processing)
    U->>DB: UPDATE status=processing
    DB-->>U: OK
    W->>S: download(key)
    S-->>W: file content
    W->>W: Process file
    W->>U: handle(processed)
    U->>DB: UPDATE status=processed
    DB-->>U: OK
    W->>Q: delete
    deactivate W
```

---

## StorageRepository トレイト

```rust
// async_trait: 非同期メソッドを持つトレイトを定義するためのマクロ
// Rust の trait では async fn を直接定義できないため、このクレートが必要
use async_trait::async_trait;
// bytes::Bytes: バイナリデータを効率的に扱うための型
// ゼロコピーでのスライス操作や参照カウントによるメモリ効率が特徴
use bytes::Bytes;

/// ストレージリポジトリ
/// S3 と Azure Blob Storage の両方に対応するための抽象インターフェース
/// Domain 層で定義し、Infrastructure 層で実装する
// #[async_trait]: このマクロにより、トレイト内で async fn を使用可能にする
#[async_trait]
// Send + Sync: スレッド間で安全に共有・送信できることを保証
// - Send: 別スレッドに所有権を移動できる
// - Sync: 複数スレッドから参照できる
// Worker はマルチスレッドで動作するため必須
pub trait StorageRepository: Send + Sync {
    /// ファイルをアップロードする
    /// 戻り値: アップロード先の URL またはキー
    async fn upload(
        &self,
        key: &str,           // ストレージ内のファイルパス（例: "uploads/2026/01/xxx/file.txt"）
        content: Bytes,      // ファイルの内容（バイナリ）
        content_type: &str,  // MIME タイプ（例: "image/png", "application/pdf"）
    ) -> Result<String, DomainError>;

    /// ファイルをダウンロードする
    /// 戻り値: ファイルの内容（バイナリ）
    async fn download(&self, key: &str) -> Result<Bytes, DomainError>;

    /// ファイルを削除する
    /// 補償トランザクションで使用（DB 失敗時に Storage から削除）
    async fn delete(&self, key: &str) -> Result<(), DomainError>;

    /// ファイルの存在確認
    /// 処理前のバリデーションに使用
    async fn exists(&self, key: &str) -> Result<bool, DomainError>;

    /// 署名付きURLを生成する
    /// クライアントに一時的なダウンロードリンクを提供する
    /// expires_in_secs: URL の有効期限（秒）
    async fn generate_presigned_url(
        &self,
        key: &str,
        expires_in_secs: u64,
    ) -> Result<String, DomainError>;
}
```

---

## S3StorageRepository の実装

```rust
use async_trait::async_trait;
use bytes::Bytes;
// reqwest: Rust の非同期 HTTP クライアント
// S3 互換 API への HTTP リクエストに使用
use reqwest::Client;

/// S3互換ストレージリポジトリ
/// LocalStack や MinIO など S3 互換サービスにも対応
pub struct S3StorageRepository {
    // HTTP クライアント（コネクションプーリング付き）
    client: Client,
    // S3 エンドポイント URL（例: http://localhost:4566）
    endpoint_url: String,
    // バケット名（例: uploads）
    bucket: String,
}

impl S3StorageRepository {
    /// 新しいリポジトリを作成
    pub fn new(endpoint_url: String, bucket: String) -> Self {
        Self {
            // Client::new() はデフォルト設定でクライアントを作成
            // 内部でコネクションプールを管理
            client: Client::new(),
            endpoint_url,
            bucket,
        }
    }

    /// オブジェクトの完全な URL を構築
    /// 例: http://localhost:4566/uploads/2026/01/xxx/file.txt
    fn object_url(&self, key: &str) -> String {
        format!("{}/{}/{}", self.endpoint_url, self.bucket, key)
    }
}

// StorageRepository トレイトの実装
#[async_trait]
impl StorageRepository for S3StorageRepository {
    /// ファイルをアップロード
    async fn upload(
        &self,
        key: &str,
        content: Bytes,
        content_type: &str,
    ) -> Result<String, DomainError> {
        // オブジェクト URL を構築
        let url = self.object_url(key);

        // HTTP PUT リクエストでファイルをアップロード
        // S3 API は PUT メソッドでオブジェクトを作成/更新
        let response = self.client
            .put(&url)
            // Content-Type ヘッダーで MIME タイプを指定
            .header("Content-Type", content_type)
            // リクエストボディにファイル内容を設定
            .body(content)
            // 非同期でリクエストを送信
            .send()
            .await
            // ネットワークエラーを DomainError に変換
            .map_err(|e| DomainError::Storage(format!("Upload error: {e}")))?;

        // ステータスコードを確認（2xx 以外はエラー）
        if !response.status().is_success() {
            return Err(DomainError::Storage("Upload failed".into()));
        }

        // 構造化ログでアップロード成功を記録
        tracing::debug!(key = %key, "File uploaded to S3");
        // S3 URI 形式で戻り値を返す
        Ok(format!("s3://{}/{}", self.bucket, key))
    }

    /// ファイルをダウンロード
    async fn download(&self, key: &str) -> Result<Bytes, DomainError> {
        let url = self.object_url(key);

        // HTTP GET リクエストでファイルを取得
        let response = self.client
            .get(&url)
            .send()
            .await
            .map_err(|e| DomainError::Storage(format!("Download error: {e}")))?;

        // 404 の場合は NotFound エラーを返す
        if response.status().as_u16() == 404 {
            return Err(DomainError::NotFound {
                entity: "File".to_string(),
                id: key.to_string(),
            });
        }

        // レスポンスボディをバイト列として取得
        response.bytes().await
            .map_err(|e| DomainError::Storage(format!("Read error: {e}")))
    }

    /// ファイルを削除
    /// 補償トランザクションでも使用（DB 失敗時に Storage から削除）
    async fn delete(&self, key: &str) -> Result<(), DomainError> {
        let url = self.object_url(key);
        // HTTP DELETE リクエストでオブジェクトを削除
        self.client.delete(&url).send().await
            .map_err(|e| DomainError::Storage(format!("Delete error: {e}")))?;
        Ok(())
    }

    /// ファイルの存在確認
    async fn exists(&self, key: &str) -> Result<bool, DomainError> {
        let url = self.object_url(key);
        let response = self.client.head(&url).send().await
            .map_err(|e| DomainError::Storage(format!("HEAD error: {e}")))?;
        Ok(response.status().is_success())
    }

    /// 署名付きURLを生成
    async fn generate_presigned_url(
        &self,
        key: &str,
        _expires_in_secs: u64,
    ) -> Result<String, DomainError> {
        // LocalStackでは署名なしURLを返す（開発用）
        // 本番環境では適切な署名付きURL生成が必要
        Ok(self.object_url(key))
    }
}
```

### 署名付き URL の生成

大容量ファイルのダウンロードには、署名付き URL を使用します。
署名付き URL は一時的なアクセス権限を持つ URL で、クライアントに直接ダウンロードリンクを提供できます。

```rust
/// オブジェクトのURLを構築
fn object_url(&self, key: &str) -> String {
    format!("{}/{}/{}", self.endpoint_url, self.bucket, key)
}
```

**Note**: 開発環境（LocalStack）では署名なしURLを返しています。
本番環境では AWS SDK の `PresigningConfig` を使用して適切な署名付きURLを生成してください。

### 本番環境での実装例（参考）

```rust
// AWS SDK を使用した本番向け実装（参考）
use aws_sdk_s3::presigning::PresigningConfig;
use std::time::Duration;

async fn generate_presigned_url_production(
    client: &aws_sdk_s3::Client,
    bucket: &str,
    key: &str,
    expires_in: Duration,
) -> Result<String, Box<dyn std::error::Error>> {
    let presigning_config = PresigningConfig::expires_in(expires_in)?;

    let presigned_request = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .presigned(presigning_config)
        .await?;

    Ok(presigned_request.uri().to_string())
}
```

---

## ファイルアップロード API

### エンドポイント

```rust
use axum::{
    // Multipart: multipart/form-data リクエストを解析するエクストラクタ
    // ファイルアップロードで使用される標準的な形式
    extract::{Multipart, State},
    http::StatusCode,
    Json,
};

/// POST /files - ファイルアップロードエンドポイント
/// Content-Type: multipart/form-data で呼び出す
async fn upload_file(
    // State: アプリケーション状態（ハンドラー等）を注入
    State(state): State<AppState>,
    // Multipart: フォームデータを非同期で解析
    // mut が必要（next_field() が内部状態を変更するため）
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<FileDto>), ApiError> {
    // multipart フォームの各フィールドを順番に処理
    // next_field() は Option<Field> を返す（None で終了）
    while let Some(field) = multipart.next_field().await? {
        // フィールド名を取得（フォームの name 属性）
        let name = field.name().unwrap_or_default();
        // "file" という名前のフィールドを探す
        if name == "file" {
            // 元のファイル名を取得（なければ "unknown"）
            let filename = field.file_name()
                .unwrap_or("unknown")
                .to_string();
            // MIME タイプを取得（なければ汎用バイナリ）
            let content_type = field.content_type()
                .unwrap_or("application/octet-stream")
                .to_string();
            // ファイル内容をバイト列として読み込み
            let data = field.bytes().await?;

            // Application Layer へのリクエストを構築
            let request = CreateFileRequest {
                original_name: filename,
                content_type,
                data,
            };

            // CQRS Handler でファイル作成処理を実行
            // Storage アップロード → DB 保存 → Queue 送信
            let file = state.create_file_handler
                .handle(request)
                .await?;

            // 201 Created とファイル情報を返す
            return Ok((StatusCode::CREATED, Json(file)));
        }
    }

    // "file" フィールドが見つからなかった場合
    Err(ApiError::BadRequest("No file provided".into()))
}
```

### CreateFileHandler

```rust
/// ファイル作成ハンドラー（CQRS コマンド）
/// Storage → DB → Queue の順で処理を実行
pub struct CreateFileHandler {
    // PostgreSQL 接続プール（書き込み用）
    writer_pool: PgPool,
    // ストレージリポジトリ（トレイトオブジェクト）
    // Arc で複数スレッドから共有可能に
    storage: Arc<dyn StorageRepository>,
    // キューリポジトリ（トレイトオブジェクト）
    queue: Arc<dyn QueueRepository>,
}

impl CreateFileHandler {
    /// ファイル作成処理を実行
    pub async fn handle(
        &self,
        request: CreateFileRequest,
    ) -> Result<FileDto, ApplicationError> {
        // 1. ストレージキーを生成
        // 形式: uploads/2026/01/{file_id}/{original_name}
        // 年月でディレクトリを分けることで管理しやすくする
        let file_id = FileId::new();
        let storage_key = format!(
            "uploads/{}/{}/{}",
            // chrono の format でパスを生成
            Utc::now().format("%Y/%m"),
            file_id,
            request.original_name
        );

        // 2. Storage に先にアップロード
        // DB より先に実行する理由:
        // - Storage は高速で失敗しにくい
        // - DB 失敗時は Storage から削除で補償可能
        self.storage.upload(
            &storage_key,
            // clone() でデータをコピー（後で File エンティティでも使用）
            request.data.clone(),
            &request.content_type,
        ).await?;

        // 3. ドメインエンティティを作成
        // バリデーションはここで実行される
        let file = File::new(
            request.original_name,
            storage_key.clone(),
            request.content_type,
            // usize → i64 への変換（DB の BIGINT に合わせる）
            request.data.len() as i64,
        )?;

        // 4. DB トランザクションを開始
        let mut tx = self.writer_pool.begin().await?;

        // 5. メタデータを DB に保存
        // &mut *tx: Transaction から PgConnection への参照を取得
        FileWriteOperations::create(&mut *tx, &file).await?;

        // 6. トランザクションをコミット
        // ここで失敗した場合は Storage から削除が必要（補償トランザクション）
        tx.commit().await?;

        // 7. Queue にメッセージを送信
        // Worker がこのメッセージを受信してファイル処理を実行
        let message = QueueMessage::file_uploaded(file.id());
        self.queue.send(&message).await?;

        // 構造化ログで処理完了を記録
        tracing::info!(file_id = %file.id(), "File uploaded");

        // DTO に変換して返す
        Ok(FileDto::from(file))
    }
}
```

---

## 補償トランザクション

ファイルアップロードでは、Storage → DB → Queue の順で操作を行います。この順序は意図的に設計されています。Storage へのアップロードは高速で失敗しにくく、DB 操作が最も失敗リスクが高いため、先に Storage に保存することでリトライの複雑さを軽減しています。以下の図は、各ステップでの失敗時の対応を示しています。DB 操作が失敗した場合は、Storage からファイルを削除する「補償トランザクション」を実行して、孤立ファイルを防ぎます。Queue 送信の失敗はログ出力のみで、DB にレコードがあるためバッチ処理で復旧可能です。

```mermaid
sequenceDiagram
    autonumber
    participant Handler
    participant Storage
    participant DB
    participant Queue

    Handler->>Storage: upload file
    Storage-->>Handler: OK

    Handler->>DB: BEGIN
    Handler->>DB: INSERT metadata

    alt DB失敗
        Handler->>DB: ROLLBACK
        Handler->>Storage: delete file (補償)
        Handler-->>Handler: Return Error
    else DB成功
        Handler->>DB: COMMIT
    end

    Handler->>Queue: send message
    alt Queue失敗
        Note over Handler: ログ出力のみ
    end

    Handler-->>Handler: Return Success
```

### 実装例

```rust
// ========================================
// Step 1: Storage にアップロード
// ========================================
// DB より先に実行する理由:
// - Storage 操作は一般的に高速で失敗しにくい
// - DB 失敗時は Storage から削除するだけで補償可能
// ? 演算子でエラー時は即座にリターン
self.storage.upload(&storage_key, request.data.clone(), &request.content_type)
    .await?;

// ========================================
// Step 2: DB トランザクション開始
// ========================================
let mut tx = self.writer_pool.begin().await?;

// ========================================
// Step 3: DB 保存を試行
// ========================================
// ? 演算子ではなく Result を保持（失敗時に補償処理を実行するため）
let result = FileWriteOperations::create(&mut *tx, &file).await;

if let Err(e) = result {
    // ========================================
    // 補償トランザクション: DB 失敗時
    // ========================================
    // トランザクションをロールバック
    // .ok() でエラーを無視（既に失敗しているため）
    tx.rollback().await.ok();
    // Storage からファイルを削除（孤立ファイルを防ぐ）
    // .ok() でエラーを無視（ベストエフォート）
    self.storage.delete(&storage_key).await.ok();
    // 元のエラーを返す
    return Err(ApplicationError::from(e));
}

// ========================================
// Step 4: コミット
// ========================================
if let Err(e) = tx.commit().await {
    // ========================================
    // 補償トランザクション: コミット失敗時
    // ========================================
    // コミット失敗 = データは保存されていない
    // Storage から削除して一貫性を保つ
    self.storage.delete(&storage_key).await.ok();
    return Err(ApplicationError::Internal(e.to_string()));
}

// ========================================
// Step 5: Queue 送信
// ========================================
// Queue 送信は失敗しても致命的ではない
// - DB にレコードがあるため、後からバッチ処理で復旧可能
// - ログを出力して監視アラートで検知
if let Err(e) = self.queue.send(&message).await {
    // warn!: エラーだが処理は継続
    tracing::warn!(error = %e, "Failed to send queue message");
}
```

---

## AWS S3 vs Azure Blob Storage

### 設定の違い

| 項目           | AWS S3                  | Azure Blob               |
| -------------- | ----------------------- | ------------------------ |
| 認証           | Access Key + Secret     | Connection String        |
| エンドポイント | `http://localhost:4566` | `http://localhost:10000` |
| コンテナ名     | Bucket                  | Container                |

### 設定ファイル

```yaml
# AWS (LocalStack)
storage:
  provider: aws
  aws:
    region: ap-northeast-1
    endpoint_url: http://localhost:4566
    bucket_name: uploads

# Azure (Azurite)
storage:
  provider: azure
  azure:
    connection_string: http://127.0.0.1:10000
    account_name: devstoreaccount1
    container_name: uploads
```

---

## 動作確認

### ファイルアップロード

```bash
# テストファイル作成
echo "Hello, World!" > test.txt

# アップロード
curl -X POST http://localhost:8000/files \
  -F "file=@test.txt;type=text/plain"
```

### 期待されるレスポンス

```json
{
  "id": "660e8400-e29b-41d4-a716-446655440001",
  "original_name": "test.txt",
  "storage_key": "uploads/2026/01/xxx/test.txt",
  "content_type": "text/plain",
  "size_bytes": 14,
  "status": "uploaded",
  "created_at": "2026-01-31T12:00:00Z"
}
```

### Worker 処理後

```bash
# ステータス確認
curl http://localhost:8000/files/660e8400-e29b-41d4-a716-446655440001

# 期待: status が "processed" になっている
```

---

## まとめ

| コンポーネント             | 役割                                       |
| -------------------------- | ------------------------------------------ |
| StorageRepository          | Storage 操作の抽象化                       |
| S3StorageRepository        | AWS S3 実装                                |
| AzureBlobStorageRepository | Azure Blob 実装                            |
| CreateFileHandler          | ファイルアップロード、補償トランザクション |
| FileProcessor              | Worker でのファイル処理                    |

---

## 関連ドキュメント

### 外部リソース

- [AWS S3 ドキュメント](https://docs.aws.amazon.com/s3/)
- [Azure Blob Storage](https://learn.microsoft.com/ja-jp/azure/storage/blobs/)
- [LocalStack](https://localstack.cloud/)

---

**Next →** Chapter 10: 本番品質のトランザクション管理
