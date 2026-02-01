//! ファイルステータス更新コマンド

use domain::value_objects::FileId;
use infrastructure::database::{FileReadOperations, FileWriteOperations};
use serde::Deserialize;
use sqlx::PgPool;

use crate::dto::FileDto;
use crate::error::ApplicationError;

/// ファイルステータス更新リクエスト
#[derive(Debug, Deserialize)]
pub struct UpdateFileStatusRequest {
    pub file_id: String,
    pub status: String,
    pub error_message: Option<String>,
}

/// ファイルステータス更新ハンドラー
pub struct UpdateFileStatusHandler {
    writer_pool: PgPool,
}

impl UpdateFileStatusHandler {
    pub fn new(writer_pool: PgPool) -> Self {
        Self { writer_pool }
    }

    pub async fn handle(
        &self,
        request: UpdateFileStatusRequest,
    ) -> Result<FileDto, ApplicationError> {
        // 1. FileIdパース
        let file_id: FileId = request
            .file_id
            .parse()
            .map_err(|_| ApplicationError::Validation("Invalid file ID".to_string()))?;

        // 2. トランザクション開始
        let mut tx = self
            .writer_pool
            .begin()
            .await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        // 3. ファイル取得（トランザクション内）
        let mut file = FileReadOperations::find_by_id(&mut *tx, &file_id)
            .await?
            .ok_or_else(|| ApplicationError::NotFound(format!("File {file_id} not found")))?;

        // 4. ステータス更新
        match request.status.as_str() {
            "processing" => {
                file.start_processing().map_err(ApplicationError::Domain)?;
            }
            "processed" => {
                file.mark_processed().map_err(ApplicationError::Domain)?;
            }
            "failed" => {
                let error_msg = request
                    .error_message
                    .unwrap_or_else(|| "Unknown error".to_string());
                file.fail(error_msg).map_err(ApplicationError::Domain)?;
            }
            _ => {
                return Err(ApplicationError::Validation(format!(
                    "Invalid status: {}",
                    request.status
                )));
            }
        }

        // 5. DB保存（トランザクション内）
        FileWriteOperations::update(&mut *tx, &file).await?;

        // 6. コミット
        tx.commit()
            .await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        tracing::info!(file_id = %file_id, status = %request.status, "File status updated");

        Ok(FileDto::from(file))
    }
}
