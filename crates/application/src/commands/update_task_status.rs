//! タスクステータス更新コマンド

use domain::value_objects::{TaskId, TaskStatus};
use infrastructure::database::{TaskReadOperations, TaskWriteOperations};
use serde::Deserialize;
use sqlx::PgPool;

use crate::dto::TaskDto;
use crate::error::ApplicationError;

/// ステータス更新リクエスト
#[derive(Debug, Deserialize)]
pub struct UpdateTaskStatusRequest {
    pub task_id: String,
    pub status: String,
}

/// ステータス更新ハンドラー
pub struct UpdateTaskStatusHandler {
    writer_pool: PgPool,
}

impl UpdateTaskStatusHandler {
    pub fn new(writer_pool: PgPool) -> Self {
        Self { writer_pool }
    }

    pub async fn handle(
        &self,
        request: UpdateTaskStatusRequest,
    ) -> Result<TaskDto, ApplicationError> {
        // 1. TaskIdパース
        let task_id: TaskId = request
            .task_id
            .parse()
            .map_err(|_| ApplicationError::Validation("Invalid task ID".to_string()))?;

        // 2. 新しいステータスパース
        let new_status: TaskStatus = request
            .status
            .parse()
            .map_err(|_| ApplicationError::Validation("Invalid status".to_string()))?;

        // 3. トランザクション開始
        let mut tx = self
            .writer_pool
            .begin()
            .await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        // 4. タスク取得（トランザクション内で読み取り）
        let mut task = TaskReadOperations::find_by_id(&mut *tx, &task_id)
            .await?
            .ok_or_else(|| ApplicationError::NotFound(format!("Task {task_id} not found")))?;

        // 5. ステータス更新
        match new_status {
            TaskStatus::Processing => task.start_processing()?,
            TaskStatus::Completed => task.complete()?,
            TaskStatus::Failed => task.fail()?,
            TaskStatus::Pending => task.retry()?,
        }

        // 6. DB保存（トランザクション内）
        TaskWriteOperations::update(&mut *tx, &task).await?;

        // 7. コミット
        tx.commit()
            .await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        tracing::info!(
            task_id = %task.id(),
            new_status = %task.status(),
            "Task status updated"
        );

        Ok(TaskDto::from(task))
    }
}
