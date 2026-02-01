//! タスクエンティティ

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::value_objects::{TaskId, TaskStatus};

/// タスクエンティティ
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    id: TaskId,
    title: String,
    description: Option<String>,
    status: TaskStatus,
    retry_count: u32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl Task {
    /// タスクタイトルの最大長
    pub const MAX_TITLE_LENGTH: usize = 255;
    /// タスク説明の最大長
    pub const MAX_DESCRIPTION_LENGTH: usize = 4096;

    /// 新しいタスクを作成する
    pub fn new(title: String, description: Option<String>) -> Result<Self, DomainError> {
        // バリデーション
        if title.is_empty() {
            return Err(DomainError::Validation("Title cannot be empty".to_string()));
        }
        if title.len() > Self::MAX_TITLE_LENGTH {
            return Err(DomainError::Validation(format!(
                "Title exceeds maximum length of {} characters",
                Self::MAX_TITLE_LENGTH
            )));
        }
        if let Some(ref desc) = description {
            if desc.len() > Self::MAX_DESCRIPTION_LENGTH {
                return Err(DomainError::Validation(format!(
                    "Description exceeds maximum length of {} characters",
                    Self::MAX_DESCRIPTION_LENGTH
                )));
            }
        }

        let now = Utc::now();
        Ok(Self {
            id: TaskId::new(),
            title,
            description,
            status: TaskStatus::Pending,
            retry_count: 0,
            created_at: now,
            updated_at: now,
        })
    }

    /// DBから復元する（バリデーションなし）
    #[must_use]
    pub fn restore(
        id: TaskId,
        title: String,
        description: Option<String>,
        status: TaskStatus,
        retry_count: u32,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            title,
            description,
            status,
            retry_count,
            created_at,
            updated_at,
        }
    }

    // Getters
    #[must_use]
    pub fn id(&self) -> &TaskId {
        &self.id
    }

    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    #[must_use]
    pub fn status(&self) -> TaskStatus {
        self.status
    }

    #[must_use]
    pub fn retry_count(&self) -> u32 {
        self.retry_count
    }

    #[must_use]
    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    #[must_use]
    pub fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    // 状態遷移メソッド

    /// 処理を開始する（Pending -> Processing）
    pub fn start_processing(&mut self) -> Result<(), DomainError> {
        if !self.status.can_transition_to(TaskStatus::Processing) {
            return Err(DomainError::InvalidStateTransition {
                from: self.status.to_string(),
                to: TaskStatus::Processing.to_string(),
            });
        }
        self.status = TaskStatus::Processing;
        self.updated_at = Utc::now();
        Ok(())
    }

    /// 処理を完了する（Processing -> Completed）
    pub fn complete(&mut self) -> Result<(), DomainError> {
        if !self.status.can_transition_to(TaskStatus::Completed) {
            return Err(DomainError::InvalidStateTransition {
                from: self.status.to_string(),
                to: TaskStatus::Completed.to_string(),
            });
        }
        self.status = TaskStatus::Completed;
        self.updated_at = Utc::now();
        Ok(())
    }

    /// 処理を失敗させる（Processing -> Failed）
    pub fn fail(&mut self) -> Result<(), DomainError> {
        if !self.status.can_transition_to(TaskStatus::Failed) {
            return Err(DomainError::InvalidStateTransition {
                from: self.status.to_string(),
                to: TaskStatus::Failed.to_string(),
            });
        }
        self.status = TaskStatus::Failed;
        self.retry_count += 1;
        self.updated_at = Utc::now();
        Ok(())
    }

    /// リトライする（Failed -> Pending）
    pub fn retry(&mut self) -> Result<(), DomainError> {
        if !self.status.can_transition_to(TaskStatus::Pending) {
            return Err(DomainError::InvalidStateTransition {
                from: self.status.to_string(),
                to: TaskStatus::Pending.to_string(),
            });
        }
        self.status = TaskStatus::Pending;
        self.updated_at = Utc::now();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_task_creation() {
        let task = Task::new("Test Task".to_string(), Some("Description".to_string())).unwrap();

        assert_eq!(task.title(), "Test Task");
        assert_eq!(task.description(), Some("Description"));
        assert_eq!(task.status(), TaskStatus::Pending);
        assert_eq!(task.retry_count(), 0);
    }

    #[test]
    fn test_task_empty_title() {
        let result = Task::new(String::new(), None);
        assert!(result.is_err());
    }

    #[test]
    fn test_task_title_too_long() {
        let long_title = "a".repeat(Task::MAX_TITLE_LENGTH + 1);
        let result = Task::new(long_title, None);
        assert!(result.is_err());
    }

    #[test]
    fn test_task_state_transitions() {
        let mut task = Task::new("Test".to_string(), None).unwrap();

        // Pending -> Processing
        assert!(task.start_processing().is_ok());
        assert_eq!(task.status(), TaskStatus::Processing);

        // Processing -> Completed
        assert!(task.complete().is_ok());
        assert_eq!(task.status(), TaskStatus::Completed);
    }

    #[test]
    fn test_task_invalid_transition() {
        let mut task = Task::new("Test".to_string(), None).unwrap();

        // Pending -> Completed は不正
        assert!(task.complete().is_err());
    }

    #[test]
    fn test_task_fail_and_retry() {
        let mut task = Task::new("Test".to_string(), None).unwrap();
        task.start_processing().unwrap();

        // Processing -> Failed
        assert!(task.fail().is_ok());
        assert_eq!(task.status(), TaskStatus::Failed);
        assert_eq!(task.retry_count(), 1);

        // Failed -> Pending (リトライ)
        assert!(task.retry().is_ok());
        assert_eq!(task.status(), TaskStatus::Pending);
        assert_eq!(task.retry_count(), 1); // retry_countは維持
    }
}
