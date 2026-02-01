//! タスクリポジトリ実装
//!
//! CQRS: Read/Write分離
//! トランザクションサポート: PgExecutorを受け取る関数で対応

use domain::entities::Task;
use domain::value_objects::{TaskId, TaskStatus};

use crate::error::InfrastructureError;

/// タスク書き込み操作
///
/// PgExecutorを受け取ることで、PgPoolとTransaction両方で動作
pub struct TaskWriteOperations;

impl TaskWriteOperations {
    /// タスクを作成する
    pub async fn create<'e, E>(executor: E, task: &Task) -> Result<(), InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        sqlx::query(
            r"
            INSERT INTO tasks (id, title, description, status, retry_count, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ",
        )
        .bind(task.id().as_uuid())
        .bind(task.title())
        .bind(task.description())
        .bind(task.status().to_string())
        .bind(task.retry_count() as i32)
        .bind(task.created_at())
        .bind(task.updated_at())
        .execute(executor)
        .await?;

        Ok(())
    }

    /// タスクを更新する
    pub async fn update<'e, E>(executor: E, task: &Task) -> Result<(), InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let result = sqlx::query(
            r"
            UPDATE tasks
            SET title = $2, description = $3, status = $4, retry_count = $5, updated_at = $6
            WHERE id = $1
            ",
        )
        .bind(task.id().as_uuid())
        .bind(task.title())
        .bind(task.description())
        .bind(task.status().to_string())
        .bind(task.retry_count() as i32)
        .bind(task.updated_at())
        .execute(executor)
        .await?;

        if result.rows_affected() == 0 {
            return Err(InfrastructureError::Database(format!(
                "Task not found: {}",
                task.id()
            )));
        }

        Ok(())
    }

    /// タスクを削除する
    pub async fn delete<'e, E>(executor: E, id: &TaskId) -> Result<(), InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let result = sqlx::query("DELETE FROM tasks WHERE id = $1")
            .bind(id.as_uuid())
            .execute(executor)
            .await?;

        if result.rows_affected() == 0 {
            return Err(InfrastructureError::Database(format!(
                "Task not found: {id}"
            )));
        }

        Ok(())
    }
}

/// DBから取得したタスク行
#[derive(sqlx::FromRow)]
pub struct TaskRow {
    pub id: uuid::Uuid,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub retry_count: i32,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl TryFrom<TaskRow> for Task {
    type Error = InfrastructureError;

    fn try_from(row: TaskRow) -> Result<Self, Self::Error> {
        let status: TaskStatus = row.status.parse().map_err(|_| {
            InfrastructureError::Database(format!("Invalid status: {}", row.status))
        })?;

        Ok(Task::restore(
            TaskId::from(row.id),
            row.title,
            row.description,
            status,
            row.retry_count as u32,
            row.created_at,
            row.updated_at,
        ))
    }
}

/// タスク読み取り操作
///
/// Reader Endpoint経由での読み取り操作
pub struct TaskReadOperations;

impl TaskReadOperations {
    /// IDでタスクを取得する
    pub async fn find_by_id<'e, E>(
        executor: E,
        id: &TaskId,
    ) -> Result<Option<Task>, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let row: Option<TaskRow> = sqlx::query_as(
            "SELECT id, title, description, status, retry_count, created_at, updated_at FROM tasks WHERE id = $1",
        )
        .bind(id.as_uuid())
        .fetch_optional(executor)
        .await?;

        row.map(Task::try_from).transpose()
    }

    /// 全タスクを取得する
    pub async fn find_all<'e, E>(executor: E) -> Result<Vec<Task>, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let rows: Vec<TaskRow> = sqlx::query_as(
            "SELECT id, title, description, status, retry_count, created_at, updated_at FROM tasks ORDER BY created_at DESC",
        )
        .fetch_all(executor)
        .await?;

        rows.into_iter().map(Task::try_from).collect()
    }

    /// ステータスでタスクを検索する
    pub async fn find_by_status<'e, E>(
        executor: E,
        status: TaskStatus,
    ) -> Result<Vec<Task>, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let rows: Vec<TaskRow> = sqlx::query_as(
            "SELECT id, title, description, status, retry_count, created_at, updated_at FROM tasks WHERE status = $1 ORDER BY created_at DESC",
        )
        .bind(status.to_string())
        .fetch_all(executor)
        .await?;

        rows.into_iter().map(Task::try_from).collect()
    }

    /// ページネーション付きでタスクを取得する
    pub async fn find_paginated<'e, E>(
        executor: E,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<Task>, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let rows: Vec<TaskRow> = sqlx::query_as(
            "SELECT id, title, description, status, retry_count, created_at, updated_at FROM tasks ORDER BY created_at DESC LIMIT $1 OFFSET $2",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(executor)
        .await?;

        rows.into_iter().map(Task::try_from).collect()
    }

    /// タスク数をカウントする
    pub async fn count<'e, E>(executor: E) -> Result<i64, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM tasks")
            .fetch_one(executor)
            .await?;

        Ok(count)
    }

    /// ステータス別にタスク数をカウントする
    pub async fn count_by_status<'e, E>(
        executor: E,
        status: TaskStatus,
    ) -> Result<i64, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM tasks WHERE status = $1")
            .bind(status.to_string())
            .fetch_one(executor)
            .await?;

        Ok(count)
    }
}
