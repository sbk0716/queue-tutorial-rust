# Rust + Axumで学ぶ 実践キューイングシステム入門

AWS / Azure 対応の非同期処理システムを Rust で構築するチュートリアル。Clean Architecture と CQRS パターンを採用。

## 学べること

- Clean Architecture（5層構造）によるレイヤー分離
- CQRS パターン（Reader/Writer 分離）でスケーラブルな設計
- マルチクラウド対応（AWS SQS/S3、Azure Queue/Blob）
- Rust 非同期プログラミング（Tokio、Axum）
- PostgreSQL トランザクション管理と Generic Executor パターン
- Dead Letter Queue（DLQ）によるポイズンメッセージ対策
- Exponential Backoff による効率的なポーリング

## 対象読者

Rust と Docker の基礎知識がある方

---

# 免責事項

本書は執筆時点（2026年2月）の情報に基づいています。ライブラリのバージョンアップにより動作が変わる可能性があるため、最新情報は各公式ドキュメントをご確認ください。

本書のコードは**学習目的**であり、本番環境での使用には認証強化・監視設定・セキュリティ対策等の追加が必要です。

本書の情報はご自身の責任でご利用ください。著者は内容の保証を行わず、利用に起因する損害について一切の責任を負いません。
