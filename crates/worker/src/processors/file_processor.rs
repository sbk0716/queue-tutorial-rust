//! ファイルプロセッサ

use std::sync::Arc;

use async_trait::async_trait;

use application::commands::{UpdateFileStatusHandler, UpdateFileStatusRequest};
use domain::entities::QueueMessage;
use domain::repositories::StorageRepository;

use super::MessageProcessor;

/// ファイルプロセッサ
pub struct FileProcessor {
    update_file_status_handler: Arc<UpdateFileStatusHandler>,
    /// ストレージリポジトリ（ファイル変換処理で使用予定）
    #[allow(dead_code)]
    storage: Arc<dyn StorageRepository>,
}

impl FileProcessor {
    pub fn new(
        update_file_status_handler: Arc<UpdateFileStatusHandler>,
        storage: Arc<dyn StorageRepository>,
    ) -> Self {
        Self {
            update_file_status_handler,
            storage,
        }
    }
}

#[async_trait]
impl MessageProcessor for FileProcessor {
    async fn process(&self, message: &QueueMessage) -> anyhow::Result<()> {
        // ペイロードからファイルIDを抽出
        let file_id = message
            .extract_file_id()
            .ok_or_else(|| anyhow::anyhow!("Missing file_id in payload"))?;

        tracing::info!(file_id = %file_id, "Processing file");

        // ステータスを処理中に更新
        let processing_request = UpdateFileStatusRequest {
            file_id: file_id.clone(),
            status: "processing".to_string(),
            error_message: None,
        };
        self.update_file_status_handler
            .handle(processing_request)
            .await?;

        // 実際のファイル処理（ここでは単純にスリープ）
        // 本番環境ではS3からダウンロードして変換処理などを行う
        tracing::debug!(file_id = %file_id, "Executing file processing...");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        // ステータスを完了に更新
        let completed_request = UpdateFileStatusRequest {
            file_id: file_id.clone(),
            status: "processed".to_string(),
            error_message: None,
        };
        self.update_file_status_handler
            .handle(completed_request)
            .await?;

        tracing::info!(file_id = %file_id, "File processing completed");

        Ok(())
    }
}
