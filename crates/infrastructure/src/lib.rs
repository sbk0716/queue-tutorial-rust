//! Infrastructure Layer - インフラストラクチャ層
//!
//! 外部サービスとの接続を実装します。
//! - データベース（PostgreSQL / Aurora）
//! - キュー（AWS SQS / Azure Queue）
//! - ストレージ（AWS S3 / Azure Blob）

pub mod database;
pub mod error;
pub mod providers;
pub mod queue;
pub mod storage;

pub use error::InfrastructureError;
