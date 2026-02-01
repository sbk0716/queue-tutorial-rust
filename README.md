# Rust Queue Tutorial

AWS SQS / Azure Queue Storage を使用したキューイングシステムのRust実装。
Clean Architecture + CQRS パターン採用。

## 主な特徴

- **Clean Architecture**: 5層構造（Domain/Application/Infrastructure/Presentation/Shared）
- **CQRS**: Reader/Writer DB分離対応（Aurora等のマルチエンドポイント対応）
- **マルチクラウド**: AWS（SQS/S3）と Azure（Queue Storage/Blob Storage）の切替可能
- **トランザクション管理**: Generic Executor パターン + 補償トランザクション
- **Rust 2024 Edition**: 最新の workspace.dependencies / workspace.lints 活用

## クイックスタート

### LocalStack（デフォルト）

```bash
make up && make migrate
cargo run -p api      # ターミナル1
cargo run -p worker   # ターミナル2
make demo
```

### Azurite（Azure）

```bash
make up-azure && make migrate
CONFIG_PATH=config/local-azure.yaml cargo run -p api
CONFIG_PATH=config/local-azure.yaml cargo run -p worker
```

## ドキュメント

- [アーキテクチャ](docs/architecture.md) - 全体構成、レイヤー、CQRS
- [シーケンス図](docs/sequence-diagrams.md) - API処理フロー、補償トランザクション
- [セットアップ](docs/setup.md) - LocalStack/Azurite セットアップ詳細
- [API仕様](docs/api.md) - エンドポイント一覧、使用例
- [設定](docs/configuration.md) - 設定ファイル、環境変数

## 技術スタック

| 分類          | 技術                          |
| ------------- | ----------------------------- |
| 言語          | Rust 1.85                     |
| Web Framework | Axum 0.8                      |
| Database      | PostgreSQL (sqlx)             |
| Queue         | AWS SQS / Azure Queue Storage |
| Storage       | AWS S3 / Azure Blob Storage   |
| Local Dev     | LocalStack, Azurite           |

## ライセンス

MIT
