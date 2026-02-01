//! ファイル取得クエリ

use domain::value_objects::FileId;
use infrastructure::database::FileReadOperations;
use sqlx::PgPool;

use crate::dto::FileDto;
use crate::error::ApplicationError;

/// ファイル取得ハンドラー
pub struct GetFileHandler {
    reader_pool: PgPool,
}

impl GetFileHandler {
    pub fn new(reader_pool: PgPool) -> Self {
        Self { reader_pool }
    }

    pub async fn handle(&self, file_id: &str) -> Result<FileDto, ApplicationError> {
        // 1. FileIdパース
        let file_id: FileId = file_id
            .parse()
            .map_err(|_| ApplicationError::Validation("Invalid file ID".to_string()))?;

        // 2. ファイル取得（Reader使用）
        let file = FileReadOperations::find_by_id(&self.reader_pool, &file_id)
            .await?
            .ok_or_else(|| ApplicationError::NotFound(format!("File {file_id} not found")))?;

        Ok(FileDto::from(file))
    }
}
