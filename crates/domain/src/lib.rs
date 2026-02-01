//! Domain Layer - ドメイン層
//!
//! ビジネスロジックの中核を担います。
//! - エンティティ
//! - 値オブジェクト
//! - リポジトリトレイト（インターフェース）

pub mod entities;
pub mod error;
pub mod repositories;
pub mod value_objects;

pub use error::DomainError;
