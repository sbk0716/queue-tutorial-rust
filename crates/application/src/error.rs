//! アプリケーション層エラー

use domain::DomainError;
use infrastructure::InfrastructureError;
use thiserror::Error;

/// アプリケーション層のエラー型
#[derive(Debug, Error)]
pub enum ApplicationError {
    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Domain error: {0}")]
    Domain(#[from] DomainError),

    #[error("Infrastructure error: {0}")]
    Infrastructure(#[from] InfrastructureError),

    #[error("Internal error: {0}")]
    Internal(String),
}
