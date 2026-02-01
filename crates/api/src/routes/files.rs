//! ファイルエンドポイント

use axum::{
    Json, Router,
    extract::{Multipart, Path, State},
    http::StatusCode,
    routing::{get, post},
};
use bytes::BytesMut;

use application::commands::CreateFileRequest;
use application::dto::FileDto;

use crate::error::ApiError;
use crate::state::AppState;

/// ファイルルーター
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/files", post(upload_file))
        .route("/files", get(list_files))
        .route("/files/{id}", get(get_file))
}

/// POST /files - ファイルアップロード（multipart/form-data）
async fn upload_file(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<FileDto>), ApiError> {
    // multipartからファイルを取得
    let mut original_name: Option<String> = None;
    let mut content_type: Option<String> = None;
    let mut content = BytesMut::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::bad_request(format!("Failed to read multipart: {e}")))?
    {
        let name = field.name().unwrap_or("").to_string();

        if name == "file" {
            original_name = field.file_name().map(String::from);
            content_type = field.content_type().map(String::from);

            let data = field
                .bytes()
                .await
                .map_err(|e| ApiError::bad_request(format!("Failed to read file: {e}")))?;

            content.extend_from_slice(&data);
        }
    }

    // バリデーション
    let original_name =
        original_name.ok_or_else(|| ApiError::bad_request("File name is required"))?;
    let content_type = content_type.unwrap_or_else(|| "application/octet-stream".to_string());

    if content.is_empty() {
        return Err(ApiError::bad_request("File content is empty"));
    }

    // ハンドラー呼び出し
    let request = CreateFileRequest {
        original_name,
        content_type,
        content: content.freeze(),
    };

    let file = state.create_file_handler.handle(request).await?;

    tracing::info!(file_id = %file.id, "File uploaded via API");

    Ok((StatusCode::CREATED, Json(file)))
}

/// GET /files - ファイル一覧
async fn list_files(State(state): State<AppState>) -> Result<Json<Vec<FileDto>>, ApiError> {
    let files = state.list_files_handler.handle().await?;
    Ok(Json(files))
}

/// GET /files/{id} - ファイル取得
async fn get_file(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<FileDto>, ApiError> {
    let file = state.get_file_handler.handle(&id).await?;
    Ok(Json(file))
}
