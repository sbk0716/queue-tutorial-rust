# おわりに

**目的**: 本書の総まとめと本番環境への移行ガイドを提供する
**対象**: 本番運用を検討している開発者

---

> 📍 **Step 3 / 3**: エラーハンドリングと本番品質
>
> 本Chapterは、本番環境で運用するための品質強化を行う Step 3 の一部です。

---

## 本書で学んだこと

### 概要

| Part   | Chapter | 内容                              |
| ------ | ------- | --------------------------------- |
| 基礎編 | 1-5     | 環境構築、Queue の基礎、CQRS 基礎 |
| 実装編 | 6-8     | API・Worker の実装、E2E 動作確認  |
| 拡張編 | 9-10    | Storage・補償トランザクション     |
| 応用編 | 11-12   | エラーハンドリング・DLQ・本番移行 |

### 完成したシステム

本書で構築したシステムは、非同期処理とマルチクラウド対応を実現するクラウドネイティブなアーキテクチャです。以下の図は、すべてのコンポーネントがどのように連携するかを示しています。ユーザーは REST API でタスクやファイルを操作し、API は PostgreSQL にメタデータを保存、Storage にファイルを保存、Queue に処理リクエストを投入します。Worker は Queue をポーリングして非同期にタスクを処理し、結果を DB に反映します。設定ファイルを切り替えるだけで AWS と Azure を選択でき、ベンダーロックインを回避しています。

```mermaid
flowchart TB
    subgraph Client
        U[ユーザー]
    end

    subgraph API["Axum API"]
        EP["/tasks, /files"]
    end

    subgraph Database["PostgreSQL"]
        DB[(tasks, files)]
    end

    subgraph CloudServices["AWS or Azure"]
        Q[(Queue<br/>SQS/Queue Storage)]
        S[(Storage<br/>S3/Blob Storage)]
    end

    subgraph Worker["Worker"]
        P[Processor]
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

---

## 技術的なハイライト

### Clean Architecture

5層構造でレイヤーを分離し、依存関係を制御しました。

```
crates/
├── shared/             # 設定、ユーティリティ
├── domain/             # エンティティ、値オブジェクト、trait
├── application/        # CQRS ハンドラー
├── infrastructure/     # DB、Queue、Storage 実装
├── api/                # Axum HTTP サーバー
└── worker/             # Queue ポーリング
```

**なぜこの設計か？**
- **テスト容易性**: Infrastructure 層をモックに差し替えてユニットテストが可能
- **変更の局所化**: DB を PostgreSQL から別の DB に変えても Domain/Application 層は変更不要
- **チーム開発**: レイヤーごとに担当を分けて並行開発が可能

### CQRS パターン

Command（書き込み）と Query（読み取り）を分離し、Aurora 等の Writer/Reader 分離に対応しました。

| 種別    | 操作                   | 接続先 |
| ------- | ---------------------- | ------ |
| Command | INSERT, UPDATE, DELETE | Writer |
| Query   | SELECT                 | Reader |

**なぜこの設計か？**
- **スケーラビリティ**: 読み取り負荷が高い場合、Reader のレプリカを増やせる
- **パフォーマンス**: Writer への負荷を軽減し、書き込み性能を維持
- **本番対応**: Aurora や Azure SQL Database の Reader エンドポイントをそのまま活用

### Generic Executor パターン

`PgPool` でも `Transaction` でも動作するリポジトリを実装しました。

```rust
pub async fn create<'e, E>(executor: E, task: &Task) -> Result<(), InfrastructureError>
where
    E: sqlx::PgExecutor<'e>,
{
    sqlx::query("INSERT INTO ...").execute(executor).await?;
    Ok(())
}
```

**なぜこの設計か？**

| 操作種別     | 渡す Executor      | 理由                                                |
| ------------ | ------------------ | --------------------------------------------------- |
| 読み取り専用 | `PgPool`（Reader） | トランザクション不要、Reader で負荷分散             |
| 書き込み操作 | `Transaction`      | 障害時の一貫性を保証（単発でも Transaction を使用） |

- **トランザクション境界の柔軟性**: Application 層がトランザクションを管理し、複数リポジトリを同一トランザクションで操作可能
- **責務の分離**: リポジトリはトランザクションの有無を意識せず、SQL 実行のみに集中
- **テスト容易性**: テスト時にトランザクションを渡してロールバックすれば、データのクリーンアップが簡単

### マルチクラウド対応

設定ファイルの切り替えだけで AWS と Azure を切り替え可能にしました。

```yaml
# AWS (LocalStack)
queue:
  provider: aws

# Azure (Azurite)
queue:
  provider: azure
```

**なぜこの設計か？**
- **ベンダーロックイン回避**: 特定クラウドに依存せず、コスト・機能で最適なサービスを選択可能
- **段階的移行**: 既存の Azure 環境から AWS への移行を設定変更のみで実現
- **開発効率**: LocalStack/Azurite で本番同等の動作確認が可能

---

## 本番環境への道

本番運用に向けて必要な設定と検討事項をまとめます。

### クラウドサービスの設定

| 環境     | AWS            | Azure             |
| -------- | -------------- | ----------------- |
| ローカル | LocalStack     | Azurite           |
| 本番     | Amazon SQS, S3 | Azure Queue, Blob |

### データベースの設定

本番環境では設定ファイルではなく、環境変数で設定します（SSM Parameter Store / Secrets Manager から注入）。

```bash
# 本番環境（ECS タスク定義などで設定）
APP__DATABASE__WRITER__URL=postgres://admin:password@writer.cluster.rds.amazonaws.com:5432/app
APP__DATABASE__WRITER__MAX_CONNECTIONS=10
APP__DATABASE__READER__URL=postgres://admin:password@reader.cluster.rds.amazonaws.com:5432/app
APP__DATABASE__READER__MAX_CONNECTIONS=20
```

### 認証方法の変更

本番環境では IAM Role や Managed Identity を使用します。

| 環境     | AWS              | Azure            |
| -------- | ---------------- | ---------------- |
| ローカル | 固定アクセスキー | 接続文字列       |
| 本番     | IAM Role         | Managed Identity |

```rust
// AWS - IAM Role を自動的に使用
let config = aws_config::load_defaults(BehaviorVersion::latest()).await;
let client = aws_sdk_sqs::Client::new(&config);

// Azure - DefaultAzureCredential を使用
let credential = DefaultAzureCredential::new()?;
```

### 監視とスケーリング

| カテゴリ     | AWS          | Azure                |
| ------------ | ------------ | -------------------- |
| 監視         | CloudWatch   | Azure Monitor        |
| トレーシング | X-Ray        | Application Insights |
| スケーリング | Auto Scaling | VMSS / AKS           |

### セキュリティ

| 対策             | 説明                             |
| ---------------- | -------------------------------- |
| VPC / VNET       | プライベートネットワーク内で通信 |
| Private Endpoint | パブリックアクセスを無効化       |
| IAM / RBAC       | 最小権限の原則                   |
| Secrets Manager  | シークレット管理                 |

### 運用改善

| 項目       | 推奨                     |
| ---------- | ------------------------ |
| ログ       | 構造化ログ（JSON 形式）  |
| メトリクス | キュー長、処理時間の監視 |
| アラート   | 異常検知時の通知         |
| CI/CD      | 自動デプロイパイプライン |

---

## デプロイオプション

### コンテナベース

```dockerfile
# Dockerfile
FROM rust:1.85 AS builder
WORKDIR /app
COPY . .
RUN cargo build --release

FROM debian:bookworm-slim
COPY --from=builder /app/target/release/api /usr/local/bin/
COPY --from=builder /app/target/release/worker /usr/local/bin/
```

### Kubernetes

```yaml
# k8s/deployment.yaml
apiVersion: apps/v1
kind: Deployment
metadata:
  name: queue-api
spec:
  replicas: 3
  template:
    spec:
      containers:
      - name: api
        image: your-registry/queue-api:latest
        ports:
        - containerPort: 8000
```

### サーバーレス

| サービス | AWS                   | Azure                      |
| -------- | --------------------- | -------------------------- |
| API      | Lambda + API Gateway  | Azure Functions            |
| Worker   | Lambda (SQS トリガー) | Functions (Queue トリガー) |

---

## 発展的なトピック

本書で構築したシステムをさらに発展させるためのトピックを紹介します。
以下のトレードオフと代替案を理解することで、要件に応じた設計判断が可能になります。

### 本書の設計上のトレードオフ

| 項目             | 現在の選択           | 代替案                         |
| ---------------- | -------------------- | ------------------------------ |
| 一貫性モデル     | 結果整合性           | Saga パターン、Outbox パターン |
| べき等性         | 未実装               | メッセージ ID による重複排除   |
| トランザクション | 補償トランザクション | 2PC、分散トランザクション      |
| スケーリング     | 手動                 | キュー長に応じた自動スケール   |

---

## FAQ

### LocalStack/Azurite と実サービスの違い

| 項目   | エミュレーター       | 実サービス |
| ------ | -------------------- | ---------- |
| 用途   | ローカル開発・テスト | 本番運用   |
| コスト | 無料                 | 従量課金   |
| SLA    | なし                 | 99.9%+     |
| 機能   | 一部制限あり         | フル機能   |

### 本番で使う前に強化すべき点

- 認証・認可の実装（JWT、OAuth）
- レート制限の実装
- ログ出力の構造化（JSON 形式）
- 監視・アラートの設定
- セキュリティ設定（RBAC、VNET/VPC）
- CI/CD パイプラインの構築

---

## まとめ

本書で構築したシステムの技術スタックは以下の通りです。

| 分類          | 技術                                |
| ------------- | ----------------------------------- |
| 言語          | Rust 1.85                           |
| Web Framework | Axum 0.8                            |
| Async Runtime | Tokio                               |
| Database      | PostgreSQL (sqlx)                   |
| Queue         | AWS SQS / Azure Queue Storage       |
| Storage       | AWS S3 / Azure Blob Storage         |
| Local Dev     | LocalStack, Azurite, Docker Compose |

### 学んだパターン

| パターン             | 説明                         |
| -------------------- | ---------------------------- |
| Clean Architecture   | レイヤー分離、依存関係の制御 |
| CQRS                 | Command/Query の責務分離     |
| Generic Executor     | トランザクション透過性       |
| 補償トランザクション | 分散システムの整合性         |
| Exponential Backoff  | 効率的なポーリング           |
| Dead Letter Queue    | ポイズンメッセージ対策       |

---

## 次のステップ

本書を読み終えた方への推奨学習パスです。

1. **実際にデプロイする** - AWS または Azure に本番環境を構築
2. **認証を追加する** - JWT や OAuth による認証
3. **監視を設定する** - CloudWatch / Azure Monitor
4. **CI/CD を構築する** - GitHub Actions / Azure Pipelines
5. **スケーリングを実装する** - Kubernetes / ECS

---

## 関連ドキュメント

### 外部リソース

- [Axum 公式ドキュメント](https://docs.rs/axum/latest/axum/)
- [Tokio 公式](https://tokio.rs/)
- [sqlx GitHub](https://github.com/launchbadge/sqlx)
- [AWS SQS ドキュメント](https://docs.aws.amazon.com/sqs/)
- [Azure Queue Storage ドキュメント](https://learn.microsoft.com/ja-jp/azure/storage/queues/)
- [LocalStack](https://localstack.cloud/)
- [Azurite GitHub](https://github.com/Azure/Azurite)

### Rust 学習リソース

- [The Rust Programming Language](https://doc.rust-lang.org/book/)
- [Rust by Example](https://doc.rust-lang.org/rust-by-example/)
- [Asynchronous Programming in Rust](https://rust-lang.github.io/async-book/)

---

---

## 全ステップ完了

おめでとうございます！3つのステップすべてが完了しました。

### 構築した最終システム

```
API → Storage → PostgreSQL(Transaction) → Queue → Worker → DLQ
```

### ステップ別の成果

| ステップ | 内容               | 成果物                 |
| -------- | ------------------ | ---------------------- |
| Step 1   | Queue + PostgreSQL | 基本的なキューシステム |
| Step 2   | Storage 追加       | ファイル処理システム   |
| Step 3   | エラーハンドリング | 本番品質のシステム     |

---

本書が、皆様のクラウドネイティブ開発の第一歩となれば幸いです。
