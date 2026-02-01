//! 日時ユーティリティ

use chrono::{DateTime, Utc};

/// 現在のUTC日時を取得する
#[must_use]
pub fn now() -> DateTime<Utc> {
    Utc::now()
}

/// ISO 8601形式の文字列に変換する
#[must_use]
pub fn to_iso_string(dt: &DateTime<Utc>) -> String {
    dt.to_rfc3339()
}

/// ISO 8601形式の文字列からパースする
pub fn from_iso_string(s: &str) -> Result<DateTime<Utc>, chrono::ParseError> {
    DateTime::parse_from_rfc3339(s).map(|dt| dt.with_timezone(&Utc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_now() {
        let dt = now();
        assert!(dt.timestamp() > 0);
    }

    #[test]
    fn test_iso_string_roundtrip() {
        let dt = now();
        let s = to_iso_string(&dt);
        let parsed = from_iso_string(&s).unwrap();

        // ナノ秒の精度の違いがあるため、秒単位で比較
        assert_eq!(dt.timestamp(), parsed.timestamp());
    }
}
