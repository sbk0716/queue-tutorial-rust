//! ストレージリポジトリトレイト

use async_trait::async_trait;
use bytes::Bytes;

use crate::error::DomainError;

/// ストレージリポジトリ
#[async_trait]
pub trait StorageRepository: Send + Sync {
    /// ファイルをアップロードする
    async fn upload(
        &self,
        key: &str,
        content: Bytes,
        content_type: &str,
    ) -> Result<String, DomainError>;

    /// ファイルをダウンロードする
    async fn download(&self, key: &str) -> Result<Bytes, DomainError>;

    /// ファイルを削除する
    async fn delete(&self, key: &str) -> Result<(), DomainError>;

    /// ファイルの存在確認
    async fn exists(&self, key: &str) -> Result<bool, DomainError>;

    /// 署名付きURLを生成する（ダウンロード用）
    async fn generate_presigned_url(
        &self,
        key: &str,
        expires_in_secs: u64,
    ) -> Result<String, DomainError>;
}
