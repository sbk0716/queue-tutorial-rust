//! ID生成ユーティリティ

use uuid::Uuid;

/// 新しいUUID v4を生成する
#[must_use]
pub fn generate_id() -> String {
    Uuid::new_v4().to_string()
}

/// UUIDを検証する
#[must_use]
pub fn is_valid_uuid(s: &str) -> bool {
    Uuid::parse_str(s).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_id() {
        let id1 = generate_id();
        let id2 = generate_id();

        assert_ne!(id1, id2);
        assert!(is_valid_uuid(&id1));
        assert!(is_valid_uuid(&id2));
    }

    #[test]
    fn test_is_valid_uuid() {
        assert!(is_valid_uuid("550e8400-e29b-41d4-a716-446655440000"));
        assert!(!is_valid_uuid("invalid-uuid"));
        assert!(!is_valid_uuid(""));
    }
}
