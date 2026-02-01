//! ファイル一覧クエリ

use infrastructure::database::FileReadOperations;
use sqlx::PgPool;

use crate::dto::FileDto;
use crate::error::ApplicationError;

/// ファイル一覧ハンドラー
pub struct ListFilesHandler {
    reader_pool: PgPool,
}

impl ListFilesHandler {
    pub fn new(reader_pool: PgPool) -> Self {
        Self { reader_pool }
    }

    pub async fn handle(&self) -> Result<Vec<FileDto>, ApplicationError> {
        let files = FileReadOperations::find_all(&self.reader_pool).await?;
        Ok(files.into_iter().map(FileDto::from).collect())
    }
}
