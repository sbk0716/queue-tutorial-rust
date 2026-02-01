//! AWS S3互換ストレージリポジトリ実装（reqwestベース）
//!
//! `LocalStackと互換性のあるHTTP` REST API実装

use async_trait::async_trait;
use bytes::Bytes;
use reqwest::Client;

use domain::error::DomainError;
use domain::repositories::StorageRepository;

/// S3互換ストレージリポジトリ（HTTPベース）
pub struct S3StorageRepository {
    client: Client,
    endpoint_url: String,
    bucket: String,
}

impl S3StorageRepository {
    #[must_use]
    pub fn new(endpoint_url: String, bucket: String) -> Self {
        Self {
            client: Client::new(),
            endpoint_url,
            bucket,
        }
    }

    /// オブジェクトのURLを構築
    fn object_url(&self, key: &str) -> String {
        format!("{}/{}/{}", self.endpoint_url, self.bucket, key)
    }
}

#[async_trait]
impl StorageRepository for S3StorageRepository {
    async fn upload(
        &self,
        key: &str,
        content: Bytes,
        content_type: &str,
    ) -> Result<String, DomainError> {
        let url = self.object_url(key);

        let response = self
            .client
            .put(&url)
            .header("Content-Type", content_type)
            .body(content)
            .send()
            .await
            .map_err(|e| DomainError::Storage(format!("Upload error: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(DomainError::Storage(format!(
                "S3 upload error: {status} - {body}"
            )));
        }

        tracing::debug!(key = %key, "File uploaded to S3");

        Ok(format!("s3://{}/{}", self.bucket, key))
    }

    async fn download(&self, key: &str) -> Result<Bytes, DomainError> {
        let url = self.object_url(key);

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| DomainError::Storage(format!("Download error: {e}")))?;

        if !response.status().is_success() {
            if response.status().as_u16() == 404 {
                return Err(DomainError::NotFound {
                    entity: "File".to_string(),
                    id: key.to_string(),
                });
            }
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(DomainError::Storage(format!(
                "S3 download error: {status} - {body}"
            )));
        }

        let bytes = response
            .bytes()
            .await
            .map_err(|e| DomainError::Storage(format!("Read error: {e}")))?;

        tracing::debug!(key = %key, size = bytes.len(), "File downloaded from S3");

        Ok(bytes)
    }

    async fn delete(&self, key: &str) -> Result<(), DomainError> {
        let url = self.object_url(key);

        let response = self
            .client
            .delete(&url)
            .send()
            .await
            .map_err(|e| DomainError::Storage(format!("Delete error: {e}")))?;

        if !response.status().is_success() && response.status().as_u16() != 404 {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(DomainError::Storage(format!(
                "S3 delete error: {status} - {body}"
            )));
        }

        tracing::debug!(key = %key, "File deleted from S3");

        Ok(())
    }

    async fn exists(&self, key: &str) -> Result<bool, DomainError> {
        let url = self.object_url(key);

        let response = self
            .client
            .head(&url)
            .send()
            .await
            .map_err(|e| DomainError::Storage(format!("HEAD error: {e}")))?;

        Ok(response.status().is_success())
    }

    async fn generate_presigned_url(
        &self,
        key: &str,
        _expires_in_secs: u64,
    ) -> Result<String, DomainError> {
        // LocalStackでは署名なしURLを返す（開発用）
        // 本番環境では適切な署名付きURL生成が必要
        Ok(self.object_url(key))
    }
}
