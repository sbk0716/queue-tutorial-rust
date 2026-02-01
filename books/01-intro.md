# はじめに

**目的**: 本書の概要と非同期処理システムの設計思想を理解する
**対象**: Rust の基本と Docker を扱える初心者〜中級エンジニア

---

## この本について

本書は、**クラウドサービスを使った非同期処理システムを Rust で構築する方法**を実践を通じて学ぶチュートリアルです。

Clean Architecture と CQRS パターンを採用し、AWS と Azure の両方に対応したマルチクラウドなシステムを構築します。

### サンプルコード

本書のサンプルコードは GitHub で公開しています。

https://github.com/sbk0716/queue-tutorial-rust

読み終える頃には、以下の技術を組み合わせた実用的なシステムを手元で動かせるようになります。

| 技術                                | 役割                             |
| ----------------------------------- | -------------------------------- |
| PostgreSQL                          | タスク・ファイルのメタデータ管理 |
| Queue (AWS SQS/Azure Queue Storage) | メッセージによる非同期通信       |
| Storage (AWS S3/Azure Blob Storage) | ファイルの永続化                 |

---

## なぜ非同期処理が必要なのか

### 同期処理の問題

以下の図は、同期処理と非同期処理の違いを示しています。同期処理では、ユーザーは処理完了まで待機する必要があります。

```mermaid
sequenceDiagram
    autonumber
    participant U as ユーザー
    participant A as API
    participant W as 処理

    Note over U,W: 同期処理（問題あり）
    U->>A: ファイルアップロード
    activate A
    A->>W: 処理開始
    activate W
    Note right of W: 5分間の処理
    W-->>A: 処理完了
    deactivate W
    A-->>U: レスポンス
    deactivate A
    Note over U: 5分間待機
```

### 非同期処理による解決

非同期処理では、時間のかかる処理をバックグラウンドに委譲し、ユーザーには即座にレスポンスを返します。

```mermaid
sequenceDiagram
    autonumber
    participant U as ユーザー
    participant A as API
    participant Q as Queue
    participant W as Worker

    Note over U,W: 非同期処理（解決）
    U->>A: ファイルアップロード
    activate A
    A->>Q: メッセージ投入
    A-->>U: 受付完了
    deactivate A
    Note over U: 即座に解放

    Q->>W: メッセージ取得
    activate W
    Note right of W: バックグラウンド処理
    W-->>Q: 処理完了・削除
    deactivate W
```

### 同期 vs 非同期の比較

| 観点             | 同期処理           | 非同期処理             |
| ---------------- | ------------------ | ---------------------- |
| レスポンス速度   | 処理完了まで待機   | 即座に返却             |
| スケーラビリティ | API がボトルネック | Worker を増設可能      |
| 耐障害性         | 失敗時に再実行困難 | リトライ機構を実装可能 |
| 結合度           | API と処理が密結合 | 疎結合で独立開発可能   |

---

## 本書で作るもの

以下の図は、本書で構築するシステムの全体像を示しています。

```mermaid
flowchart TB
    subgraph Client
        U[ユーザー]
    end

    subgraph API["Axum Server"]
        EP["/tasks, /files"]
    end

    subgraph Database["PostgreSQL"]
        DB[(tasks, files)]
    end

    subgraph CloudServices["AWS or Azure"]
        Q[(Queue<br/>SQS/Queue Storage)]
        S[(Storage<br/>S3/Blob Storage)]
    end

    subgraph Worker["Worker Process"]
        P[Processors]
    end

    U -->|①REST API| EP
    EP -->|②CRUD| DB
    EP -->|③ファイル保存| S
    EP -->|④メッセージ投入| Q
    Q -->|⑤ポーリング| P
    P -->|⑥ファイル取得| S
    P -->|⑦ステータス更新| DB
```

### 処理フローの詳細

| ステップ | 処理内容       | 説明                                             |
| -------- | -------------- | ------------------------------------------------ |
| ①        | REST API       | ユーザーがタスク作成やファイルアップロード       |
| ②        | CRUD           | PostgreSQL にメタデータを保存                    |
| ③        | ファイル保存   | Storage (S3/Blob Storage) にファイル実体を保存   |
| ④        | メッセージ投入 | Queue (SQS/Queue Storage) に処理リクエストを投入 |
| ⑤        | ポーリング     | Worker が Queue からメッセージを取得             |
| ⑥        | ファイル取得   | Worker が Storage からファイルを取得して処理     |
| ⑦        | ステータス更新 | PostgreSQL のステータスを completed に更新       |

### 各コンポーネントの役割分担

本システムでは、各コンポーネントが明確な責務を持ちます。

| コンポーネント | 責務                       | データ例                          |
| -------------- | -------------------------- | --------------------------------- |
| PostgreSQL     | メタデータ・ステータス管理 | `{status, created_at, file_size}` |
| Queue          | 処理リクエストの伝達       | `{task_id, event_type}`           |
| Storage        | ファイル実体の保存         | アップロードされた画像・文書      |

> **設計判断**: なぜ PostgreSQL を使うのか？
>
> Azure Table Storage でも状態管理は可能ですが、PostgreSQL を採用することで以下のメリットがあります：
> - トランザクションによるデータ整合性
> - 複雑なクエリ（JOIN、集計）のサポート
> - 既存のスキルセットの活用
> - CQRS パターンの Writer/Reader 分離に対応

---

## アーキテクチャの特徴

本書では、単純なチュートリアルを超えた本格的な設計パターンを採用しています。

### Clean Architecture

5層構造でレイヤーを分離し、外部サービスへの依存を内側のレイヤーから隔離します。

```mermaid
flowchart TB
    subgraph Presentation["Presentation Layer"]
        API["api crate"]
        Worker["worker crate"]
    end

    subgraph Application["Application Layer"]
        Commands["Commands"]
        Queries["Queries"]
    end

    subgraph Domain["Domain Layer"]
        Entities["Entities"]
        Traits["Repository Traits"]
    end

    subgraph Infrastructure["Infrastructure Layer"]
        DB["Database"]
        Queue["Queue"]
        Storage["Storage"]
    end

    API -->|コマンド実行| Commands
    API -->|クエリ実行| Queries
    Worker -->|コマンド実行| Commands
    Commands -->|エンティティ操作| Entities
    Commands -->|リポジトリ呼出| Traits
    Queries -->|リポジトリ呼出| Traits
    Infrastructure -.->|実装| Traits
```

### CQRS パターン

Command（書き込み）と Query（読み取り）を分離し、Aurora 等の Writer/Reader エンドポイント分離に対応します。

| 種別    | 操作                   | DB 接続先 |
| ------- | ---------------------- | --------- |
| Command | Create, Update, Delete | Writer    |
| Query   | Get, List              | Reader    |

### マルチクラウド対応

設定ファイルの切り替えだけで、AWS と Azure を切り替えられます。

```yaml
# AWS (LocalStack)
queue:
  provider: aws
storage:
  provider: aws

# Azure (Azurite)
queue:
  provider: azure
storage:
  provider: azure
```

---

## 段階的アプローチ

本書は 3 ステップで段階的にシステムを構築します。

### Step 1: Queue + PostgreSQL（Chapter 1-8）

最もシンプルな形から始め、CQRS の基礎と Queue によるメッセージングを学びます。

```
API → PostgreSQL → Queue → Worker → PostgreSQL 更新
```

### Step 2: Storage 追加（Chapter 9）

ファイルの永続化を追加し、実用的なファイル処理システムに拡張します。

```
API → Storage → PostgreSQL → Queue → Worker → Storage 取得
```

### Step 3: エラーハンドリング（Chapter 10-12）

トランザクション管理、補償処理、DLQ を実装し、本番品質のシステムに仕上げます。

```
API → Storage → PostgreSQL(Transaction) → Queue → Worker → DLQ
```

---

## プロジェクト構成

本書では、6 つの Rust クレートで構成されるワークスペースを使用します。

```
queue-tutorial-rust/
├── Cargo.toml              # Workspace 設定
├── compose.yaml            # Docker Compose
├── Makefile                # 開発コマンド
├── config/
│   ├── local.yaml          # ローカル開発（LocalStack）
│   └── local-azure.yaml    # ローカル開発（Azurite）
├── migrations/             # SQL マイグレーション
└── crates/
    ├── shared/             # 設定、ユーティリティ
    ├── domain/             # エンティティ、値オブジェクト
    ├── application/        # CQRS ハンドラー
    ├── infrastructure/     # DB、Queue、Storage 実装
    ├── api/                # Axum HTTP サーバー
    └── worker/             # Queue ポーリング
```

---

## 本の構成

| Part   | Chapter | 内容                              |
| ------ | ------- | --------------------------------- |
| 基礎編 | 1-5     | 環境構築、Queue の基礎、CQRS 基礎 |
| 実装編 | 6-8     | API・Worker の実装と E2E 動作確認 |
| 拡張編 | 9-10    | Storage・補償トランザクション     |
| 応用編 | 11-12   | エラーハンドリング・DLQ・本番移行 |

---

## 前提知識

| 区分 | 内容                                                  |
| ---- | ----------------------------------------------------- |
| 必須 | Rust 基本文法（所有権、async/await）、Docker 基本操作 |
| 推奨 | Axum 経験、REST API 基礎、クリーンアーキテクチャ概念  |

---

## 関連ドキュメント

### 外部リソース

- [Axum 公式ドキュメント](https://docs.rs/axum/latest/axum/)
- [AWS SQS ドキュメント](https://docs.aws.amazon.com/sqs/)
- [Azure Queue Storage ドキュメント](https://learn.microsoft.com/ja-jp/azure/storage/queues/)
- [LocalStack](https://localstack.cloud/)
- [Azurite GitHub](https://github.com/Azure/Azurite)

---

**Next →** Chapter 2: 技術スタック
