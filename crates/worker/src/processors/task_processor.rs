//! タスクプロセッサ

use std::sync::Arc;

use async_trait::async_trait;

use application::commands::{UpdateTaskStatusHandler, UpdateTaskStatusRequest};
use domain::entities::QueueMessage;

use super::MessageProcessor;

/// タスクプロセッサ
pub struct TaskProcessor {
    update_task_status_handler: Arc<UpdateTaskStatusHandler>,
}

impl TaskProcessor {
    #[must_use]
    pub fn new(update_task_status_handler: Arc<UpdateTaskStatusHandler>) -> Self {
        Self {
            update_task_status_handler,
        }
    }
}

#[async_trait]
impl MessageProcessor for TaskProcessor {
    async fn process(&self, message: &QueueMessage) -> anyhow::Result<()> {
        // ペイロードからタスクIDを抽出
        let task_id = message
            .extract_task_id()
            .ok_or_else(|| anyhow::anyhow!("Missing task_id in payload"))?;

        tracing::info!(task_id = %task_id, "Processing task");

        // ステータスを処理中に更新
        let processing_request = UpdateTaskStatusRequest {
            task_id: task_id.clone(),
            status: "processing".to_string(),
        };
        self.update_task_status_handler
            .handle(processing_request)
            .await?;

        // 実際の処理（ここでは単純にスリープ）
        tracing::debug!(task_id = %task_id, "Executing task...");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        // ステータスを完了に更新
        let completed_request = UpdateTaskStatusRequest {
            task_id: task_id.clone(),
            status: "completed".to_string(),
        };
        self.update_task_status_handler
            .handle(completed_request)
            .await?;

        tracing::info!(task_id = %task_id, "Task completed");

        Ok(())
    }
}
