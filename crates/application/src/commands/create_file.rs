//! ファイル作成コマンド（補償トランザクションパターン）

use std::sync::Arc;

use bytes::Bytes;
use domain::entities::{File, QueueMessage};
use domain::repositories::{QueueRepository, StorageRepository};
use infrastructure::database::FileWriteOperations;
use sqlx::PgPool;
use uuid::Uuid;

use crate::dto::FileDto;
use crate::error::ApplicationError;

/// ファイル作成リクエスト
pub struct CreateFileRequest {
    pub original_name: String,
    pub content_type: String,
    pub content: Bytes,
}

/// ファイル作成ハンドラー（補償トランザクション + DBトランザクション）
///
/// 処理フロー:
/// 1. S3にアップロード（トランザクション外）
/// 2. DBトランザクション開始
/// 3. DB保存（失敗時 → S3から削除）
/// 4. コミット
/// 5. キュー送信（トランザクション外、失敗時はログのみ）
pub struct CreateFileHandler {
    writer_pool: PgPool,
    storage_repo: Arc<dyn StorageRepository>,
    queue_repo: Arc<dyn QueueRepository>,
}

impl CreateFileHandler {
    pub fn new(
        writer_pool: PgPool,
        storage_repo: Arc<dyn StorageRepository>,
        queue_repo: Arc<dyn QueueRepository>,
    ) -> Self {
        Self {
            writer_pool,
            storage_repo,
            queue_repo,
        }
    }

    pub async fn handle(&self, request: CreateFileRequest) -> Result<FileDto, ApplicationError> {
        // ストレージキーを生成
        let storage_key = generate_storage_key(&request.original_name);
        let size_bytes = request.content.len() as i64;

        // Step 1: S3にアップロード（トランザクション外）
        tracing::debug!(
            storage_key = %storage_key,
            size = size_bytes,
            "Uploading file to S3"
        );

        self.storage_repo
            .upload(&storage_key, request.content, &request.content_type)
            .await?;

        tracing::info!(storage_key = %storage_key, "File uploaded to S3");

        // Step 2: エンティティ作成
        let file = File::new(
            request.original_name,
            storage_key.clone(),
            request.content_type,
            size_bytes,
        )
        .map_err(ApplicationError::Domain)?;

        // mark_uploadedでステータスをUploadedに変更
        let mut file = file;
        file.mark_uploaded().map_err(ApplicationError::Domain)?;

        // Step 3: DBトランザクション開始
        let mut tx = self
            .writer_pool
            .begin()
            .await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        // Step 4: DB保存（トランザクション内、失敗時はS3から削除）
        if let Err(e) = FileWriteOperations::create(&mut *tx, &file).await {
            // 補償処理: S3から削除
            tracing::warn!(
                storage_key = %storage_key,
                error = %e,
                "DB save failed, rolling back S3 upload"
            );

            if let Err(delete_err) = self.storage_repo.delete(&storage_key).await {
                tracing::error!(
                    storage_key = %storage_key,
                    error = %delete_err,
                    "Failed to rollback S3 upload"
                );
            }

            return Err(ApplicationError::Infrastructure(e));
        }

        // Step 5: コミット
        if let Err(e) = tx.commit().await {
            // コミット失敗時も補償処理
            tracing::warn!(
                storage_key = %storage_key,
                error = %e,
                "DB commit failed, rolling back S3 upload"
            );

            if let Err(delete_err) = self.storage_repo.delete(&storage_key).await {
                tracing::error!(
                    storage_key = %storage_key,
                    error = %delete_err,
                    "Failed to rollback S3 upload"
                );
            }

            return Err(ApplicationError::Internal(e.to_string()));
        }

        tracing::info!(file_id = %file.id(), "File saved to DB");

        // Step 6: キューに送信（トランザクション外、失敗してもログのみ）
        let message = QueueMessage::file_uploaded(file.id());
        if let Err(e) = self.queue_repo.send(&message).await {
            // キュー送信失敗はログのみ
            // DBには保存済みなので、バッチ処理やリトライで復旧可能
            tracing::warn!(
                file_id = %file.id(),
                error = %e,
                "Failed to send queue message, file is saved but requires manual processing"
            );
        } else {
            tracing::info!(file_id = %file.id(), "Queue message sent");
        }

        Ok(FileDto::from(file))
    }
}

/// ストレージキーを生成
/// Format: uploads/{year}/{month}/{uuid}/{filename}
fn generate_storage_key(original_name: &str) -> String {
    let now = chrono::Utc::now();
    let uuid = Uuid::new_v4();
    format!(
        "uploads/{}/{:02}/{}/{}",
        now.format("%Y"),
        now.format("%m"),
        uuid,
        original_name
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_storage_key() {
        let key = generate_storage_key("test.txt");
        assert!(key.starts_with("uploads/"));
        assert!(key.ends_with("/test.txt"));
    }
}
