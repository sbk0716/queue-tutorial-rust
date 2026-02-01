//! Azure Blob Storage リポジトリ実装
//!
//! Azurite（ローカルエミュレータ）およびAzure Blob Storageと互換性のある実装

use async_trait::async_trait;
use bytes::Bytes;
use reqwest::Client;

use domain::error::DomainError;
use domain::repositories::StorageRepository;

/// Azure Blob Storage リポジトリ
pub struct AzureBlobStorageRepository {
    client: Client,
    endpoint_url: String,
    account_name: String,
    container: String,
}

impl AzureBlobStorageRepository {
    /// 新しいAzure Blob Storageリポジトリを作成
    ///
    /// # Arguments
    /// * `endpoint_url` - ストレージエンドポイントURL（Azurite: `http://127.0.0.1:10000`）
    /// * `account_name` - ストレージアカウント名（Azurite: `devstoreaccount1`）
    /// * `container` - コンテナ名
    #[must_use]
    pub fn new(endpoint_url: String, account_name: String, container: String) -> Self {
        Self {
            client: Client::new(),
            endpoint_url,
            account_name,
            container,
        }
    }

    /// BlobのURLを構築
    /// Azurite形式: http://127.0.0.1:10000/{account}/{container}/{blob}
    fn blob_url(&self, key: &str) -> String {
        format!(
            "{}/{}/{}/{}",
            self.endpoint_url, self.account_name, self.container, key
        )
    }
}

#[async_trait]
impl StorageRepository for AzureBlobStorageRepository {
    async fn upload(
        &self,
        key: &str,
        content: Bytes,
        content_type: &str,
    ) -> Result<String, DomainError> {
        let url = self.blob_url(key);

        let response = self
            .client
            .put(&url)
            .header("Content-Type", content_type)
            .header("x-ms-blob-type", "BlockBlob")
            .body(content)
            .send()
            .await
            .map_err(|e| DomainError::Storage(format!("Azure upload error: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(DomainError::Storage(format!(
                "Azure Blob upload error: {status} - {body}"
            )));
        }

        tracing::debug!(key = %key, "File uploaded to Azure Blob Storage");

        Ok(format!(
            "azure://{}/{}/{}",
            self.account_name, self.container, key
        ))
    }

    async fn download(&self, key: &str) -> Result<Bytes, DomainError> {
        let url = self.blob_url(key);

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| DomainError::Storage(format!("Azure download error: {e}")))?;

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
                "Azure Blob download error: {status} - {body}"
            )));
        }

        let bytes = response
            .bytes()
            .await
            .map_err(|e| DomainError::Storage(format!("Read error: {e}")))?;

        tracing::debug!(key = %key, size = bytes.len(), "File downloaded from Azure Blob Storage");

        Ok(bytes)
    }

    async fn delete(&self, key: &str) -> Result<(), DomainError> {
        let url = self.blob_url(key);

        let response = self
            .client
            .delete(&url)
            .send()
            .await
            .map_err(|e| DomainError::Storage(format!("Azure delete error: {e}")))?;

        // 404は削除済みとみなす（冪等性）
        if !response.status().is_success() && response.status().as_u16() != 404 {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(DomainError::Storage(format!(
                "Azure Blob delete error: {status} - {body}"
            )));
        }

        tracing::debug!(key = %key, "File deleted from Azure Blob Storage");

        Ok(())
    }

    async fn exists(&self, key: &str) -> Result<bool, DomainError> {
        let url = self.blob_url(key);

        let response = self
            .client
            .head(&url)
            .send()
            .await
            .map_err(|e| DomainError::Storage(format!("Azure HEAD error: {e}")))?;

        Ok(response.status().is_success())
    }

    async fn generate_presigned_url(
        &self,
        key: &str,
        _expires_in_secs: u64,
    ) -> Result<String, DomainError> {
        // Azuriteでは署名なしURLを返す（開発用）
        // 本番環境ではSAS（Shared Access Signature）付きURLの生成が必要
        // TODO: 本番用SAS生成の実装
        Ok(self.blob_url(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_blob_url_construction() {
        let repo = AzureBlobStorageRepository::new(
            "http://127.0.0.1:10000".to_string(),
            "devstoreaccount1".to_string(),
            "uploads".to_string(),
        );

        assert_eq!(
            repo.blob_url("test/file.txt"),
            "http://127.0.0.1:10000/devstoreaccount1/uploads/test/file.txt"
        );
    }
}
