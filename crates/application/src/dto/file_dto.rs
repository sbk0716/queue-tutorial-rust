//! ファイルDTO

use chrono::{DateTime, Utc};
use domain::entities::File;
use serde::{Deserialize, Serialize};

/// ファイルDTO
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDto {
    pub id: String,
    pub original_name: String,
    pub storage_key: String,
    pub content_type: String,
    pub size_bytes: i64,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<File> for FileDto {
    fn from(file: File) -> Self {
        Self {
            id: file.id().to_string(),
            original_name: file.original_name().to_string(),
            storage_key: file.storage_key().to_string(),
            content_type: file.content_type().to_string(),
            size_bytes: file.size_bytes(),
            status: file.status().to_string(),
            error_message: file.error_message().map(String::from),
            created_at: file.created_at(),
            updated_at: file.updated_at(),
        }
    }
}
