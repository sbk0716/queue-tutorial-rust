//! Application Layer - アプリケーション層
//!
//! ユースケースを実装します。
//! - Commands（書き込み操作）
//! - Queries（読み取り操作）
//! - DTOs（Data Transfer Objects）

pub mod commands;
pub mod dto;
pub mod error;
pub mod queries;

pub use error::ApplicationError;
