//! Shared Kernel - 共通コード
//!
//! 全crateから参照される共通機能を提供します。
//! - 設定管理（AppConfig）
//! - エラー型
//! - テレメトリ（ロギング・トレーシング）
//! - ユーティリティ

pub mod config;
pub mod error;
pub mod result;
pub mod telemetry;
pub mod utils;

pub use config::AppConfig;
pub use error::AppError;
pub use result::AppResult;
