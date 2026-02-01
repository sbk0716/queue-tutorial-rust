//! タスクDTO

use chrono::{DateTime, Utc};
use domain::entities::Task;
use serde::{Deserialize, Serialize};

/// タスクDTO
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskDto {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub retry_count: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<Task> for TaskDto {
    fn from(task: Task) -> Self {
        Self {
            id: task.id().to_string(),
            title: task.title().to_string(),
            description: task.description().map(String::from),
            status: task.status().to_string(),
            retry_count: task.retry_count(),
            created_at: task.created_at(),
            updated_at: task.updated_at(),
        }
    }
}

/// タスク一覧DTO
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskListDto {
    pub items: Vec<TaskDto>,
    pub total: i64,
    pub offset: i64,
    pub limit: i64,
}
