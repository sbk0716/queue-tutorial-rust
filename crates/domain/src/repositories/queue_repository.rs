//! キューリポジトリトレイト

use async_trait::async_trait;

use crate::entities::QueueMessage;
use crate::error::DomainError;

/// キューリポジトリ
#[async_trait]
pub trait QueueRepository: Send + Sync {
    /// メッセージを送信する
    async fn send(&self, message: &QueueMessage) -> Result<String, DomainError>;

    /// メッセージを受信する
    async fn receive(&self, max_messages: i32) -> Result<Vec<QueueMessage>, DomainError>;

    /// メッセージを削除する
    async fn delete(&self, receipt_handle: &str) -> Result<(), DomainError>;

    /// Visibility Timeoutを延長する
    async fn change_visibility(
        &self,
        receipt_handle: &str,
        timeout_seconds: i32,
    ) -> Result<(), DomainError>;
}
