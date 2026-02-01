//! キューメッセージエンティティ

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::value_objects::{FileId, TaskId};

/// メッセージタイプ
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageType {
    /// タスク作成
    TaskCreated,
    /// タスク処理
    TaskProcess,
    /// ファイルアップロード
    FileUploaded,
    /// ファイル処理
    FileProcess,
}

/// キューメッセージ
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueMessage {
    /// メッセージID（キューから取得）
    pub message_id: Option<String>,
    /// 受信ハンドル（削除時に使用）
    pub receipt_handle: Option<String>,
    /// メッセージタイプ
    pub message_type: MessageType,
    /// ペイロード（JSON文字列）
    pub payload: String,
    /// 送信日時
    pub sent_at: DateTime<Utc>,
    /// 受信回数
    pub receive_count: u32,
}

impl QueueMessage {
    /// タスク作成メッセージを生成
    #[must_use]
    pub fn task_created(task_id: &TaskId) -> Self {
        let payload = serde_json::json!({
            "task_id": task_id.to_string()
        });

        Self {
            message_id: None,
            receipt_handle: None,
            message_type: MessageType::TaskCreated,
            payload: payload.to_string(),
            sent_at: Utc::now(),
            receive_count: 0,
        }
    }

    /// ファイルアップロードメッセージを生成
    #[must_use]
    pub fn file_uploaded(file_id: &FileId) -> Self {
        let payload = serde_json::json!({
            "file_id": file_id.to_string()
        });

        Self {
            message_id: None,
            receipt_handle: None,
            message_type: MessageType::FileUploaded,
            payload: payload.to_string(),
            sent_at: Utc::now(),
            receive_count: 0,
        }
    }

    /// ペイロードからタスクIDを抽出
    #[must_use]
    pub fn extract_task_id(&self) -> Option<String> {
        serde_json::from_str::<serde_json::Value>(&self.payload)
            .ok()
            .and_then(|v| {
                v.get("task_id")
                    .and_then(|id| id.as_str().map(String::from))
            })
    }

    /// ペイロードからファイルIDを抽出
    #[must_use]
    pub fn extract_file_id(&self) -> Option<String> {
        serde_json::from_str::<serde_json::Value>(&self.payload)
            .ok()
            .and_then(|v| {
                v.get("file_id")
                    .and_then(|id| id.as_str().map(String::from))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_task_created_message() {
        let task_id = TaskId::new();
        let message = QueueMessage::task_created(&task_id);

        assert_eq!(message.message_type, MessageType::TaskCreated);
        assert_eq!(message.extract_task_id(), Some(task_id.to_string()));
    }

    #[test]
    fn test_file_uploaded_message() {
        let file_id = FileId::new();
        let message = QueueMessage::file_uploaded(&file_id);

        assert_eq!(message.message_type, MessageType::FileUploaded);
        assert_eq!(message.extract_file_id(), Some(file_id.to_string()));
    }
}
