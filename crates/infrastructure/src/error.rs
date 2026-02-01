//! インフラストラクチャ層エラー
//!
//! 外部サービス（データベース、キュー、ストレージ）に関連するエラーを定義

use thiserror::Error;

/// インフラストラクチャ層のエラー型
#[derive(Debug, Error)]
pub enum InfrastructureError {
    /// データベースエラー
    #[error("Database error: {0}")]
    Database(String),

    /// キューエラー
    #[error("Queue error: {0}")]
    Queue(String),

    /// ストレージエラー
    #[error("Storage error: {0}")]
    Storage(String),

    /// 接続エラー
    #[error("Connection error: {0}")]
    Connection(String),
}

impl From<sqlx::Error> for InfrastructureError {
    fn from(err: sqlx::Error) -> Self {
        InfrastructureError::Database(err.to_string())
    }
}
