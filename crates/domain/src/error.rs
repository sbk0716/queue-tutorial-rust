//! ドメインエラー
//!
//! ドメイン層のエラー型を定義
//! Queue/Storageエラーはリポジトリトレイトで使用される
//! Databaseエラーは infrastructure::InfrastructureError に移動

use thiserror::Error;

/// ドメイン層のエラー型
#[derive(Debug, Error)]
pub enum DomainError {
    /// バリデーションエラー
    #[error("Validation error: {0}")]
    Validation(String),

    /// エンティティが見つからない
    #[error("Entity not found: {entity} with id {id}")]
    NotFound { entity: String, id: String },

    /// 不正な状態遷移
    #[error("Invalid state transition: {from} -> {to}")]
    InvalidStateTransition { from: String, to: String },

    /// キューエラー（リポジトリトレイトで使用）
    #[error("Queue error: {0}")]
    Queue(String),

    /// ストレージエラー（リポジトリトレイトで使用）
    #[error("Storage error: {0}")]
    Storage(String),
}
