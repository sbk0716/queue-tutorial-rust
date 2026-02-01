//! ヘルスチェックエンドポイント

use axum::{Json, Router, routing::get};
use serde_json::{Value, json};

use crate::state::AppState;

/// ヘルスチェックルーター
pub fn router() -> Router<AppState> {
    Router::new().route("/health", get(health_check))
}

/// GET /health
async fn health_check() -> Json<Value> {
    Json(json!({
        "status": "healthy",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}
