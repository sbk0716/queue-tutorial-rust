# 技術スタック

**目的**: 本書で使用する技術とその選定理由を理解する
**対象**: 技術選定の背景を知りたい開発者

---

> 📍 **Step 1 / 3**: Queue + PostgreSQL（基礎）
>
> 本Chapterは、シンプルなキューシステムを構築する Step 1 の一部です。
> Step 1 で構築するシステム: `API → PostgreSQL → Queue → Worker → PostgreSQL 更新`

---

## 全体アーキテクチャ

本システムは Docker Compose で管理される複数のコンテナで構成されています。以下の図は、API サーバーと Worker がどのようにデータベース、キュー、ストレージと連携するかを示しています。API はユーザーリクエストを受け付けてタスクを作成し、Worker はキューからメッセージを取得して非同期に処理を実行します。このアーキテクチャにより、リクエスト処理と実際のタスク実行を分離し、スケーラビリティと可用性を向上させています。

```mermaid
flowchart LR
    subgraph Docker["Docker Compose"]
        subgraph PG["PostgreSQL :5432"]
            DB[(tasks, files)]
        end

        subgraph Cloud["LocalStack or Azurite"]
            Q[(Queue)]
            S[(Storage)]
        end

        subgraph API["Axum :8000"]
            R[Router]
        end

        subgraph Worker["Worker :8001"]
            P[Poller]
        end
    end

    R -->|query| DB
    R -->|enqueue| Q
    R -->|upload| S
    P -->|polling| Q
    P -->|download| S
    P -->|update| DB
```

---

## 技術選定の概要

| 技術                 | 役割               | 選定理由                                  |
| -------------------- | ------------------ | ----------------------------------------- |
| Rust 1.85            | 言語               | 高パフォーマンス、メモリ安全、async/await |
| Axum 0.8             | Web フレームワーク | Tower エコシステム、型安全、高速          |
| Tokio                | 非同期ランタイム   | Rust の標準的選択、高スループット         |
| PostgreSQL           | データベース       | トランザクション、CQRS 対応               |
| LocalStack / Azurite | エミュレーター     | AWS/Azure 互換、無料                      |
| Docker Compose       | コンテナ管理       | 再現性の高い環境構築                      |

---

## 技術間の連携

本書で使用する技術は、Tokio を中心に連携して動作します。

```mermaid
flowchart LR
    subgraph "非同期ランタイム"
        Tokio[Tokio]
    end

    subgraph "Web フレームワーク"
        Axum[Axum]
    end

    subgraph "データアクセス"
        sqlx[sqlx]
        AWS[AWS SDK]
    end

    Tokio -->|"ハンドラー実行"| Axum
    Tokio -->|"非同期クエリ"| sqlx
    Tokio -->|"API呼び出し"| AWS
```

### Tokio + Axum

Axum は Tower エコシステムの一部として、Tokio ランタイム上で動作します。
`#[tokio::main]` で起動したランタイムが、すべての非同期ハンドラーを実行します。

### Tokio + sqlx

sqlx の非同期クエリは Tokio のタスクとして実行されます。
接続プールは複数の非同期タスク間で安全に共有されます。

### Tokio + AWS SDK

AWS SDK for Rust も Tokio を使用します。
S3 アップロード、SQS メッセージ送受信などがすべて非同期で実行されます。

---

## Rust 1.85

### なぜ Rust か

| 候補     | メリット                             | デメリット          |
| -------- | ------------------------------------ | ------------------- |
| **Rust** | 高パフォーマンス、メモリ安全、型安全 | 学習コスト          |
| Go       | シンプル、並行処理、高速コンパイル   | GC によるレイテンシ |
| Python   | 学習コスト低、エコシステム豊富       | パフォーマンス      |
| Node.js  | npm エコシステム、非同期処理         | 型安全性が弱い      |

> **選定理由**: 本番環境を想定し、パフォーマンスとメモリ安全性を重視して Rust を選択しました。Rust の所有権システムにより、メモリリークやデータ競合を防ぎます。

### Rust 2024 Edition の特徴

本書では Rust 2024 Edition を使用します。

```toml
# Cargo.toml
[workspace.package]
edition = "2024"
rust-version = "1.85"
```

**主な機能:**
- `async fn` in traits（安定化）
- パターンマッチングの改善
- より厳密なライフタイム推論

### 非同期処理

```rust
// Rust の async/await
async fn process(msg: QueueMessage) -> Result<(), Error> {
    let result = some_async_operation().await?;
    Ok(())
}
```

---

## Axum 0.8

### なぜ Axum か

| 候補      | 型安全             | Tower 統合       | パフォーマンス |
| --------- | ------------------ | ---------------- | -------------- |
| **Axum**  | Extractor で型安全 | 完全統合         | 最高クラス     |
| Actix-web | 良好               | 独自ミドルウェア | 最高クラス     |
| Rocket    | マクロで簡潔       | 限定的           | 高速           |
| Warp      | Filter で型安全    | 部分的           | 高速           |

> **選定理由**: Tower エコシステムとの統合、型安全な Extractor、そして Tokio との親和性を重視して Axum を選択しました。

### 基本パターン

```rust
use axum::{Router, routing::get, extract::State};

// State: アプリケーション状態の注入
async fn handler(State(state): State<AppState>) -> impl IntoResponse {
    // ...
}

// Router: ルーティング設定
let app = Router::new()
    .route("/tasks", get(list_tasks).post(create_task))
    .with_state(state);
```

---

## Tokio

### なぜ Tokio か

Tokio は Rust の非同期ランタイムのデファクトスタンダードです。

| 機能             | 説明                      |
| ---------------- | ------------------------- |
| マルチスレッド   | M:N スケジューリング      |
| I/O              | 非同期 TCP/UDP/ファイル   |
| 同期プリミティブ | Mutex, Semaphore, Channel |
| タイマー         | sleep, timeout, interval  |

```rust
#[tokio::main]
async fn main() {
    // Tokio ランタイム上でアプリケーションを実行
    let app = create_app();
    axum::serve(listener, app).await.unwrap();
}
```

---

## PostgreSQL + sqlx

### なぜ PostgreSQL か

| 候補                | トランザクション             | 複雑なクエリ             | CQRS 対応          |
| ------------------- | ---------------------------- | ------------------------ | ------------------ |
| **PostgreSQL**      | ACID 完全対応                | JOIN、CTE 等             | Writer/Reader 分離 |
| Azure Table Storage | 限定的                       | PartitionKey/RowKey のみ | 単一エンドポイント |
| DynamoDB            | 限定的（TransactWriteItems） | 限定的                   | 単一エンドポイント |

> **選定理由**: トランザクションによるデータ整合性と、Aurora 等の Writer/Reader 分離に対応するため PostgreSQL を選択しました。

### sqlx の特徴

| 機能             | 説明                           |
| ---------------- | ------------------------------ |
| コンパイル時検証 | SQL クエリをコンパイル時に検証 |
| async            | 完全な非同期サポート           |
| マイグレーション | 組み込みマイグレーションツール |
| Pool             | 接続プール管理                 |

```rust
// sqlx の基本パターン
let task = sqlx::query_as!(
    Task,
    "SELECT * FROM tasks WHERE id = $1",
    task_id
)
.fetch_optional(&pool)
.await?;
```

---

## LocalStack / Azurite

### デュアルクラウド対応

本書では、AWS と Azure の両方のエミュレーターを使用します。

| エミュレーター | クラウド | 対応サービス                |
| -------------- | -------- | --------------------------- |
| LocalStack     | AWS      | SQS, S3                     |
| Azurite        | Azure    | Queue Storage, Blob Storage |

### LocalStack（AWS 互換）

| サービス | ポート | 用途                   |
| -------- | ------ | ---------------------- |
| SQS      | 4566   | メッセージキュー       |
| S3       | 4566   | オブジェクトストレージ |

### Azurite（Azure 互換）

| サービス      | ポート | 用途             |
| ------------- | ------ | ---------------- |
| Blob Storage  | 10000  | ファイル保存     |
| Queue Storage | 10001  | メッセージキュー |

> **設計判断**: 設定ファイル（`config/local.yaml`, `config/azure.yaml`）の切り替えだけで、AWS と Azure を切り替えられる設計にしています。

---

## Cargo Workspace

### なぜワークスペース構成か

| 構成           | メリット                       | デメリット             |
| -------------- | ------------------------------ | ---------------------- |
| **Workspace**  | 依存関係一元管理、レイヤー分離 | 初期設定の複雑さ       |
| 単一パッケージ | シンプル                       | 大規模になると管理困難 |

> **選定理由**: Clean Architecture のレイヤー分離と、依存関係の一元管理のためワークスペース構成を採用しました。

### クレート構成

```
crates/
├── shared/             # 設定、ユーティリティ
├── domain/             # エンティティ、値オブジェクト、trait
├── application/        # CQRS ハンドラー
├── infrastructure/     # DB、Queue、Storage 実装
├── api/                # Axum HTTP サーバー
└── worker/             # Queue ポーリング
```

### workspace.dependencies

依存関係をルートの `Cargo.toml` で一元管理します。

```toml
# ルート Cargo.toml
[workspace.dependencies]
axum = "0.8"
tokio = { version = "1", features = ["full"] }
sqlx = { version = "0.8", features = ["runtime-tokio", "postgres"] }
serde = { version = "1", features = ["derive"] }
```

```toml
# 各クレートの Cargo.toml
[dependencies]
axum.workspace = true
tokio.workspace = true
```

---

## 主要な依存クレート

| カテゴリ      | クレート                    | 用途                     |
| ------------- | --------------------------- | ------------------------ |
| Web           | axum, tower, tower-http     | HTTP サーバー            |
| Async         | tokio                       | 非同期ランタイム         |
| Database      | sqlx                        | PostgreSQL 接続          |
| Serialization | serde, serde_json           | JSON 処理                |
| Error         | thiserror, anyhow           | エラーハンドリング       |
| Validation    | validator                   | リクエストバリデーション |
| Logging       | tracing, tracing-subscriber | ログ出力                 |
| Config        | config                      | 設定ファイル読み込み     |
| HTTP Client   | reqwest                     | 外部 API 呼び出し        |

---

## Docker Compose 構成

### コンテナ構成

| コンテナ   | イメージ                                | 役割                 |
| ---------- | --------------------------------------- | -------------------- |
| postgres   | postgres:17                             | データベース         |
| localstack | localstack/localstack                   | AWS エミュレーター   |
| azurite    | mcr.microsoft.com/azure-storage/azurite | Azure エミュレーター |

### Profile による切り替え

```yaml
# compose.yaml
services:
  postgres:
    # 常に起動
  localstack:
    # 常に起動（デフォルト）
  azurite:
    profiles:
      - azure  # --profile azure 指定時のみ起動
```

```bash
# LocalStack（デフォルト）
docker compose up -d

# Azurite 追加
docker compose --profile azure up -d
```

---

## 関連ドキュメント

### 外部リソース

- [Axum 公式ドキュメント](https://docs.rs/axum/latest/axum/)
- [Tokio 公式](https://tokio.rs/)
- [sqlx GitHub](https://github.com/launchbadge/sqlx)
- [LocalStack](https://localstack.cloud/)
- [Azurite GitHub](https://github.com/Azure/Azurite)
- [Cargo Workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html)

---

**Next →** Chapter 3: 環境構築
