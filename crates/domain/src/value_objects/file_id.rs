//! ファイルID値オブジェクト

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

use crate::error::DomainError;

/// ファイルを一意に識別するID
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FileId(Uuid);

impl FileId {
    /// `新しいFileIdを生成する`
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// 内部のUuidを取得する
    #[must_use]
    pub fn into_inner(self) -> Uuid {
        self.0
    }

    /// 内部のUuidの参照を取得する
    #[must_use]
    pub fn as_uuid(&self) -> &Uuid {
        &self.0
    }
}

impl Default for FileId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for FileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for FileId {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Uuid::parse_str(s)
            .map(FileId)
            .map_err(|_| DomainError::Validation(format!("Invalid FileId: {s}")))
    }
}

impl From<Uuid> for FileId {
    fn from(uuid: Uuid) -> Self {
        Self(uuid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_id_new() {
        let id1 = FileId::new();
        let id2 = FileId::new();
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_file_id_from_str() {
        let uuid_str = "550e8400-e29b-41d4-a716-446655440000";
        let id = FileId::from_str(uuid_str).unwrap();
        assert_eq!(id.to_string(), uuid_str);
    }
}
