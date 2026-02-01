//! ファイルステータス値オブジェクト

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

use crate::error::DomainError;

/// ファイルの処理状態
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    /// アップロード中
    Uploading,
    /// アップロード完了
    Uploaded,
    /// 処理中
    Processing,
    /// 処理完了
    Processed,
    /// 失敗
    Failed,
}

impl FileStatus {
    /// 次の状態に遷移できるかチェックする
    #[must_use]
    pub fn can_transition_to(&self, next: FileStatus) -> bool {
        matches!(
            (self, next),
            (
                FileStatus::Uploading,
                FileStatus::Uploaded | FileStatus::Failed
            ) | (FileStatus::Uploaded, FileStatus::Processing)
                | (
                    FileStatus::Processing,
                    FileStatus::Processed | FileStatus::Failed
                )
        )
    }

    /// 処理可能な状態かどうか
    #[must_use]
    pub fn is_processable(&self) -> bool {
        matches!(self, FileStatus::Uploaded)
    }

    /// 終了状態かどうか
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        matches!(self, FileStatus::Processed | FileStatus::Failed)
    }
}

impl Default for FileStatus {
    fn default() -> Self {
        Self::Uploading
    }
}

impl fmt::Display for FileStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileStatus::Uploading => write!(f, "uploading"),
            FileStatus::Uploaded => write!(f, "uploaded"),
            FileStatus::Processing => write!(f, "processing"),
            FileStatus::Processed => write!(f, "processed"),
            FileStatus::Failed => write!(f, "failed"),
        }
    }
}

impl FromStr for FileStatus {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "uploading" => Ok(FileStatus::Uploading),
            "uploaded" => Ok(FileStatus::Uploaded),
            "processing" => Ok(FileStatus::Processing),
            "processed" => Ok(FileStatus::Processed),
            "failed" => Ok(FileStatus::Failed),
            _ => Err(DomainError::Validation(format!("Invalid FileStatus: {s}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_transitions() {
        assert!(FileStatus::Uploading.can_transition_to(FileStatus::Uploaded));
        assert!(FileStatus::Uploaded.can_transition_to(FileStatus::Processing));
        assert!(FileStatus::Processing.can_transition_to(FileStatus::Processed));
        assert!(FileStatus::Processing.can_transition_to(FileStatus::Failed));
    }

    #[test]
    fn test_invalid_transitions() {
        assert!(!FileStatus::Uploading.can_transition_to(FileStatus::Processing));
        assert!(!FileStatus::Processed.can_transition_to(FileStatus::Processing));
    }
}
