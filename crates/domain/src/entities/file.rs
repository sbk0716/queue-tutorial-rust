//! ファイルエンティティ

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::value_objects::{FileId, FileStatus};

/// ファイルエンティティ
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct File {
    id: FileId,
    original_name: String,
    storage_key: String,
    content_type: String,
    size_bytes: i64,
    status: FileStatus,
    error_message: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl File {
    /// ファイル名の最大長
    pub const MAX_NAME_LENGTH: usize = 255;

    /// 新しいファイルを作成する
    pub fn new(
        original_name: String,
        storage_key: String,
        content_type: String,
        size_bytes: i64,
    ) -> Result<Self, DomainError> {
        // バリデーション
        if original_name.is_empty() {
            return Err(DomainError::Validation(
                "Original name cannot be empty".to_string(),
            ));
        }
        if original_name.len() > Self::MAX_NAME_LENGTH {
            return Err(DomainError::Validation(format!(
                "Original name exceeds maximum length of {} characters",
                Self::MAX_NAME_LENGTH
            )));
        }
        if storage_key.is_empty() {
            return Err(DomainError::Validation(
                "Storage key cannot be empty".to_string(),
            ));
        }
        if size_bytes < 0 {
            return Err(DomainError::Validation(
                "Size bytes cannot be negative".to_string(),
            ));
        }

        let now = Utc::now();
        Ok(Self {
            id: FileId::new(),
            original_name,
            storage_key,
            content_type,
            size_bytes,
            status: FileStatus::Uploading,
            error_message: None,
            created_at: now,
            updated_at: now,
        })
    }

    /// DBから復元する
    #[must_use]
    pub fn restore(
        id: FileId,
        original_name: String,
        storage_key: String,
        content_type: String,
        size_bytes: i64,
        status: FileStatus,
        error_message: Option<String>,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            original_name,
            storage_key,
            content_type,
            size_bytes,
            status,
            error_message,
            created_at,
            updated_at,
        }
    }

    // Getters
    #[must_use]
    pub fn id(&self) -> &FileId {
        &self.id
    }

    #[must_use]
    pub fn original_name(&self) -> &str {
        &self.original_name
    }

    #[must_use]
    pub fn storage_key(&self) -> &str {
        &self.storage_key
    }

    #[must_use]
    pub fn content_type(&self) -> &str {
        &self.content_type
    }

    #[must_use]
    pub fn size_bytes(&self) -> i64 {
        self.size_bytes
    }

    #[must_use]
    pub fn status(&self) -> FileStatus {
        self.status
    }

    #[must_use]
    pub fn error_message(&self) -> Option<&str> {
        self.error_message.as_deref()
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

    /// アップロード完了
    pub fn mark_uploaded(&mut self) -> Result<(), DomainError> {
        if !self.status.can_transition_to(FileStatus::Uploaded) {
            return Err(DomainError::InvalidStateTransition {
                from: self.status.to_string(),
                to: FileStatus::Uploaded.to_string(),
            });
        }
        self.status = FileStatus::Uploaded;
        self.updated_at = Utc::now();
        Ok(())
    }

    /// 処理開始
    pub fn start_processing(&mut self) -> Result<(), DomainError> {
        if !self.status.can_transition_to(FileStatus::Processing) {
            return Err(DomainError::InvalidStateTransition {
                from: self.status.to_string(),
                to: FileStatus::Processing.to_string(),
            });
        }
        self.status = FileStatus::Processing;
        self.updated_at = Utc::now();
        Ok(())
    }

    /// 処理完了
    pub fn mark_processed(&mut self) -> Result<(), DomainError> {
        if !self.status.can_transition_to(FileStatus::Processed) {
            return Err(DomainError::InvalidStateTransition {
                from: self.status.to_string(),
                to: FileStatus::Processed.to_string(),
            });
        }
        self.status = FileStatus::Processed;
        self.updated_at = Utc::now();
        Ok(())
    }

    /// 失敗
    pub fn fail(&mut self, error_message: String) -> Result<(), DomainError> {
        if !self.status.can_transition_to(FileStatus::Failed) {
            return Err(DomainError::InvalidStateTransition {
                from: self.status.to_string(),
                to: FileStatus::Failed.to_string(),
            });
        }
        self.status = FileStatus::Failed;
        self.error_message = Some(error_message);
        self.updated_at = Utc::now();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_creation() {
        let file = File::new(
            "test.txt".to_string(),
            "uploads/abc123/test.txt".to_string(),
            "text/plain".to_string(),
            1024,
        )
        .unwrap();

        assert_eq!(file.original_name(), "test.txt");
        assert_eq!(file.status(), FileStatus::Uploading);
    }

    #[test]
    fn test_file_state_transitions() {
        let mut file = File::new(
            "test.txt".to_string(),
            "uploads/abc123/test.txt".to_string(),
            "text/plain".to_string(),
            1024,
        )
        .unwrap();

        // Uploading -> Uploaded
        assert!(file.mark_uploaded().is_ok());
        assert_eq!(file.status(), FileStatus::Uploaded);

        // Uploaded -> Processing
        assert!(file.start_processing().is_ok());
        assert_eq!(file.status(), FileStatus::Processing);

        // Processing -> Processed
        assert!(file.mark_processed().is_ok());
        assert_eq!(file.status(), FileStatus::Processed);
    }
}
