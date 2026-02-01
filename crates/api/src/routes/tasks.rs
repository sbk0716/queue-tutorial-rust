//! タスクエンドポイント

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get, post, put},
};
use serde::Deserialize;

use application::commands::{CreateTaskRequest, UpdateTaskStatusRequest};
use application::dto::{TaskDto, TaskListDto};
use application::queries::ListTasksRequest;

use crate::error::ApiError;
use crate::state::AppState;

/// タスクルーター
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/tasks", post(create_task))
        .route("/tasks", get(list_tasks))
        .route("/tasks/{id}", get(get_task))
        .route("/tasks/{id}/status", put(update_task_status))
        .route("/tasks/{id}", delete(delete_task))
}

/// POST /tasks - タスク作成
async fn create_task(
    State(state): State<AppState>,
    Json(request): Json<CreateTaskRequest>,
) -> Result<(StatusCode, Json<TaskDto>), ApiError> {
    let task = state.create_task_handler.handle(request).await?;
    Ok((StatusCode::CREATED, Json(task)))
}

/// GET /tasks - タスク一覧
async fn list_tasks(
    State(state): State<AppState>,
    Query(params): Query<ListTasksParams>,
) -> Result<Json<TaskListDto>, ApiError> {
    let request = ListTasksRequest {
        offset: params.offset.unwrap_or(0),
        limit: params.limit.unwrap_or(20),
    };
    let tasks = state.list_tasks_handler.handle(request).await?;
    Ok(Json(tasks))
}

/// GET /tasks/{id} - タスク取得
async fn get_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<TaskDto>, ApiError> {
    let task = state.get_task_handler.handle(&id).await?;
    Ok(Json(task))
}

/// PUT /tasks/{id} - タスクステータス更新
async fn update_task_status(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateStatusBody>,
) -> Result<Json<TaskDto>, ApiError> {
    let request = UpdateTaskStatusRequest {
        task_id: id,
        status: body.status,
    };
    let task = state.update_task_status_handler.handle(request).await?;
    Ok(Json(task))
}

/// DELETE /tasks/{id} - タスク削除
async fn delete_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    state.delete_task_handler.handle(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// 一覧取得クエリパラメータ
#[derive(Debug, Deserialize)]
struct ListTasksParams {
    offset: Option<i64>,
    limit: Option<i64>,
}

/// ステータス更新リクエストボディ
#[derive(Debug, Deserialize)]
struct UpdateStatusBody {
    status: String,
}
