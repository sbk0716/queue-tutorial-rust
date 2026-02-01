//! APIエラーハンドリング

use application::ApplicationError;
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use domain::DomainError;
use infrastructure::InfrastructureError;
use serde_json::json;

/// APIエラー
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
}

impl ApiError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }

    pub fn unprocessable_entity(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = json!({
            "error": {
                "code": self.status.as_u16(),
                "message": self.message,
            }
        });

        (self.status, Json(body)).into_response()
    }
}

impl From<ApplicationError> for ApiError {
    fn from(err: ApplicationError) -> Self {
        match err {
            ApplicationError::Validation(msg) => ApiError::bad_request(msg),
            ApplicationError::NotFound(msg) => ApiError::not_found(msg),
            ApplicationError::Domain(e) => match e {
                DomainError::Validation(msg) => ApiError::bad_request(msg),
                DomainError::NotFound { entity, id } => {
                    ApiError::not_found(format!("{entity} with id {id} not found"))
                }
                DomainError::InvalidStateTransition { from, to } => ApiError::unprocessable_entity(
                    format!("Invalid state transition: {from} -> {to}"),
                ),
                DomainError::Queue(msg) => {
                    tracing::error!(error = %msg, "Queue error");
                    ApiError::internal("Internal server error")
                }
                DomainError::Storage(msg) => {
                    tracing::error!(error = %msg, "Storage error");
                    ApiError::internal("Internal server error")
                }
            },
            ApplicationError::Infrastructure(e) => match e {
                InfrastructureError::Database(msg) => {
                    tracing::error!(error = %msg, "Database error");
                    ApiError::internal("Internal server error")
                }
                InfrastructureError::Queue(msg) => {
                    tracing::error!(error = %msg, "Queue error");
                    ApiError::internal("Internal server error")
                }
                InfrastructureError::Storage(msg) => {
                    tracing::error!(error = %msg, "Storage error");
                    ApiError::internal("Internal server error")
                }
                InfrastructureError::Connection(msg) => {
                    tracing::error!(error = %msg, "Connection error");
                    ApiError::internal("Internal server error")
                }
            },
            ApplicationError::Internal(msg) => {
                tracing::error!(error = %msg, "Internal error");
                ApiError::internal("Internal server error")
            }
        }
    }
}
