//! タスク作成コマンド

use std::sync::Arc;

use domain::entities::QueueMessage;
use domain::entities::Task;
use domain::repositories::QueueRepository;
use infrastructure::database::TaskWriteOperations;
use serde::Deserialize;
use sqlx::PgPool;
use validator::Validate;

use crate::dto::TaskDto;
use crate::error::ApplicationError;

/// タスク作成リクエスト
#[derive(Debug, Deserialize, Validate)]
pub struct CreateTaskRequest {
    #[validate(length(min = 1, max = 255, message = "Title must be 1-255 characters"))]
    pub title: String,
    #[validate(length(max = 4096, message = "Description must be at most 4096 characters"))]
    pub description: Option<String>,
}

/// タスク作成ハンドラー
pub struct CreateTaskHandler {
    writer_pool: PgPool,
    queue_repo: Arc<dyn QueueRepository>,
}

impl CreateTaskHandler {
    pub fn new(writer_pool: PgPool, queue_repo: Arc<dyn QueueRepository>) -> Self {
        Self {
            writer_pool,
            queue_repo,
        }
    }

    pub async fn handle(&self, request: CreateTaskRequest) -> Result<TaskDto, ApplicationError> {
        // 1. バリデーション
        request
            .validate()
            .map_err(|e| ApplicationError::Validation(e.to_string()))?;

        // 2. エンティティ作成
        let task =
            Task::new(request.title, request.description).map_err(ApplicationError::Domain)?;

        // 3. トランザクション開始
        let mut tx = self
            .writer_pool
            .begin()
            .await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        // 4. DB保存（トランザクション内）
        TaskWriteOperations::create(&mut *tx, &task).await?;

        // 5. コミット
        tx.commit()
            .await
            .map_err(|e| ApplicationError::Internal(e.to_string()))?;

        // 6. キューに送信（トランザクション外）
        let message = QueueMessage::task_created(task.id());
        self.queue_repo.send(&message).await?;

        tracing::info!(task_id = %task.id(), "Task created");

        // 7. DTO変換して返却
        Ok(TaskDto::from(task))
    }
}
