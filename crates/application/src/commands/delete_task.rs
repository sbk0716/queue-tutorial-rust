//! タスク削除コマンド

use domain::value_objects::TaskId;
use infrastructure::database::{TaskReadOperations, TaskWriteOperations};
use sqlx::PgPool;

use crate::error::ApplicationError;

/// タスク削除ハンドラー
pub struct DeleteTaskHandler {
    writer_pool: PgPool,
}

impl DeleteTaskHandler {
    pub fn new(writer_pool: PgPool) -> Self {
        Self { writer_pool }
    }

    pub async fn handle(&self, task_id: &str) -> Result<(), ApplicationError> {
        // 1. TaskIdパース
        let task_id: TaskId = task_id
            .parse()
            .map_err(|_| ApplicationError::Validation("Invalid task ID".to_string()))?;

        // 2. トランザクション開始
        let mut tx = self
            .writer_pool
            .begin()
            .await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        // 3. タスク存在確認（トランザクション内）
        TaskReadOperations::find_by_id(&mut *tx, &task_id)
            .await?
            .ok_or_else(|| ApplicationError::NotFound(format!("Task {task_id} not found")))?;

        // 4. 削除（トランザクション内）
        TaskWriteOperations::delete(&mut *tx, &task_id).await?;

        // 5. コミット
        tx.commit()
            .await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        tracing::info!(task_id = %task_id, "Task deleted");

        Ok(())
    }
}
