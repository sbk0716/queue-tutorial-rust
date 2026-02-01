//! Request ID ミドルウェア
//!
//! 各リクエストにユニークなIDを付与し、トレーシングとレスポンスヘッダーに追加する。

use axum::{
    body::Body,
    extract::Request,
    http::{HeaderName, HeaderValue},
    middleware::Next,
    response::Response,
};
use uuid::Uuid;

/// Request ID ヘッダー名
pub static REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

/// Request ID ミドルウェア
///
/// - リクエストヘッダーに `X-Request-Id` があればそれを使用
/// - なければ新規UUIDを生成
/// - レスポンスヘッダーに `X-Request-Id` を追加
/// - tracing span に `request_id` フィールドを追加
pub async fn request_id_middleware(request: Request<Body>, next: Next) -> Response {
    // 既存のRequest IDを取得、なければ生成
    let request_id = request
        .headers()
        .get(&REQUEST_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map_or_else(|| Uuid::new_v4().to_string(), String::from);

    // tracing span を作成
    let span = tracing::info_span!(
        "request",
        request_id = %request_id,
        method = %request.method(),
        uri = %request.uri(),
    );

    // span 内でリクエストを処理
    let response = {
        let _guard = span.enter();
        next.run(request).await
    };

    // レスポンスヘッダーに Request ID を追加
    let mut response = response;
    if let Ok(header_value) = HeaderValue::from_str(&request_id) {
        response
            .headers_mut()
            .insert(REQUEST_ID_HEADER.clone(), header_value);
    }

    response
}
