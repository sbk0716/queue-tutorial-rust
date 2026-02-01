//! ルーター設定

pub mod files;
pub mod health;
pub mod tasks;

use std::time::Duration;

use axum::http::{HeaderName, HeaderValue, Method};
use axum::{Router, http::StatusCode, middleware};
use shared::config::{AppConfig, CorsConfig};
use tower_http::cors::{Any, CorsLayer};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

use crate::middleware::request_id_middleware;
use crate::state::AppState;

/// CORS設定からCorsLayerを構築する
fn build_cors_layer(cors_config: &CorsConfig) -> CorsLayer {
    let mut cors = CorsLayer::new();

    // オリジン設定
    if cors_config.allowed_origins.is_empty() {
        cors = cors.allow_origin(Any);
    } else {
        let origins: Vec<HeaderValue> = cors_config
            .allowed_origins
            .iter()
            .filter_map(|o| o.parse().ok())
            .collect();
        cors = cors.allow_origin(origins);
    }

    // メソッド設定
    if cors_config.allowed_methods.is_empty() {
        cors = cors.allow_methods(Any);
    } else {
        let methods: Vec<Method> = cors_config
            .allowed_methods
            .iter()
            .filter_map(|m| m.parse().ok())
            .collect();
        cors = cors.allow_methods(methods);
    }

    // ヘッダー設定
    if cors_config.allowed_headers.is_empty() {
        cors = cors.allow_headers(Any);
    } else {
        let headers: Vec<HeaderName> = cors_config
            .allowed_headers
            .iter()
            .filter_map(|h| h.parse().ok())
            .collect();
        cors = cors.allow_headers(headers);
    }

    // 認証情報の許可
    if cors_config.allow_credentials {
        cors = cors.allow_credentials(true);
    }

    // プリフライトキャッシュ
    cors = cors.max_age(Duration::from_secs(cors_config.max_age_secs));

    cors
}

/// ルーターを構築する
pub fn create_router(state: AppState, config: &AppConfig) -> Router {
    let cors = build_cors_layer(&config.api.cors);

    let timeout = TimeoutLayer::with_status_code(
        StatusCode::REQUEST_TIMEOUT,
        Duration::from_secs(config.api.timeout_secs),
    );
    let body_limit = RequestBodyLimitLayer::new(config.api.body_limit_bytes);

    Router::new()
        .merge(health::router())
        .merge(tasks::router())
        .merge(files::router())
        .layer(middleware::from_fn(request_id_middleware))
        .layer(TraceLayer::new_for_http())
        .layer(timeout)
        .layer(body_limit)
        .layer(cors)
        .with_state(state)
}
