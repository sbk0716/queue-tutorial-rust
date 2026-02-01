//! タスク一覧クエリ

use infrastructure::database::TaskReadOperations;
use serde::Deserialize;
use sqlx::PgPool;

use crate::dto::{TaskDto, TaskListDto};
use crate::error::ApplicationError;

/// 一覧取得リクエスト
#[derive(Debug, Deserialize)]
pub struct ListTasksRequest {
    #[serde(default)]
    pub offset: i64,
    #[serde(default = "default_limit")]
    pub limit: i64,
}

fn default_limit() -> i64 {
    20
}

impl Default for ListTasksRequest {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: default_limit(),
        }
    }
}

/// タスク一覧ハンドラー
pub struct ListTasksHandler {
    reader_pool: PgPool,
}

impl ListTasksHandler {
    pub fn new(reader_pool: PgPool) -> Self {
        Self { reader_pool }
    }

    pub async fn handle(&self, request: ListTasksRequest) -> Result<TaskListDto, ApplicationError> {
        // 1. タスク一覧取得（Reader使用）
        let tasks =
            TaskReadOperations::find_paginated(&self.reader_pool, request.offset, request.limit)
                .await?;

        // 2. 総数取得
        let total = TaskReadOperations::count(&self.reader_pool).await?;

        // 3. DTO変換
        let items: Vec<TaskDto> = tasks.into_iter().map(TaskDto::from).collect();

        Ok(TaskListDto {
            items,
            total,
            offset: request.offset,
            limit: request.limit,
        })
    }
}
