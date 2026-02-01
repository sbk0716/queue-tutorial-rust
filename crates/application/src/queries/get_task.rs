//! タスク取得クエリ

use domain::value_objects::TaskId;
use infrastructure::database::TaskReadOperations;
use sqlx::PgPool;

use crate::dto::TaskDto;
use crate::error::ApplicationError;

/// タスク取得ハンドラー
pub struct GetTaskHandler {
    reader_pool: PgPool,
}

impl GetTaskHandler {
    pub fn new(reader_pool: PgPool) -> Self {
        Self { reader_pool }
    }

    pub async fn handle(&self, task_id: &str) -> Result<TaskDto, ApplicationError> {
        // 1. TaskIdパース
        let task_id: TaskId = task_id
            .parse()
            .map_err(|_| ApplicationError::Validation("Invalid task ID".to_string()))?;

        // 2. タスク取得（Reader使用）
        let task = TaskReadOperations::find_by_id(&self.reader_pool, &task_id)
            .await?
            .ok_or_else(|| ApplicationError::NotFound(format!("Task {task_id} not found")))?;

        Ok(TaskDto::from(task))
    }
}
