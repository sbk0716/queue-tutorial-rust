//! ヘルスチェックサーバー

use axum::{Json, Router, routing::get};
use serde_json::{Value, json};
use tokio::net::TcpListener;

/// ヘルスチェックサーバーを起動する
pub async fn start_health_server(port: u16) -> anyhow::Result<()> {
    let app = Router::new().route("/health", get(health_check));

    let addr = format!("0.0.0.0:{port}");
    let listener = TcpListener::bind(&addr).await?;

    tracing::info!(address = %addr, "Health server listening");

    axum::serve(listener, app).await?;

    Ok(())
}

/// GET /health
async fn health_check() -> Json<Value> {
    Json(json!({
        "status": "healthy",
        "service": "worker",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}
