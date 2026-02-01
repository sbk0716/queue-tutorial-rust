//! ファイルリポジトリ実装
//!
//! CQRS: Read/Write分離
//! トランザクションサポート: PgExecutorを受け取る関数で対応

use domain::entities::File;
use domain::value_objects::{FileId, FileStatus};

use crate::error::InfrastructureError;

/// ファイル書き込み操作
///
/// PgExecutorを受け取ることで、PgPoolとTransaction両方で動作
pub struct FileWriteOperations;

impl FileWriteOperations {
    /// ファイルを作成する
    pub async fn create<'e, E>(executor: E, file: &File) -> Result<(), InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        sqlx::query(
            r"
            INSERT INTO files (id, original_name, storage_key, content_type, size_bytes, status, error_message, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            ",
        )
        .bind(file.id().as_uuid())
        .bind(file.original_name())
        .bind(file.storage_key())
        .bind(file.content_type())
        .bind(file.size_bytes())
        .bind(file.status().to_string())
        .bind(file.error_message())
        .bind(file.created_at())
        .bind(file.updated_at())
        .execute(executor)
        .await?;

        Ok(())
    }

    /// ファイルを更新する
    pub async fn update<'e, E>(executor: E, file: &File) -> Result<(), InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let result = sqlx::query(
            r"
            UPDATE files
            SET original_name = $2, storage_key = $3, content_type = $4, size_bytes = $5, status = $6, error_message = $7, updated_at = $8
            WHERE id = $1
            ",
        )
        .bind(file.id().as_uuid())
        .bind(file.original_name())
        .bind(file.storage_key())
        .bind(file.content_type())
        .bind(file.size_bytes())
        .bind(file.status().to_string())
        .bind(file.error_message())
        .bind(file.updated_at())
        .execute(executor)
        .await?;

        if result.rows_affected() == 0 {
            return Err(InfrastructureError::Database(format!(
                "File not found: {}",
                file.id()
            )));
        }

        Ok(())
    }

    /// ファイルを削除する
    pub async fn delete<'e, E>(executor: E, id: &FileId) -> Result<(), InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let result = sqlx::query("DELETE FROM files WHERE id = $1")
            .bind(id.as_uuid())
            .execute(executor)
            .await?;

        if result.rows_affected() == 0 {
            return Err(InfrastructureError::Database(format!(
                "File not found: {id}"
            )));
        }

        Ok(())
    }
}

/// DBから取得したファイル行
#[derive(sqlx::FromRow)]
pub struct FileRow {
    pub id: uuid::Uuid,
    pub original_name: String,
    pub storage_key: String,
    pub content_type: String,
    pub size_bytes: i64,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl TryFrom<FileRow> for File {
    type Error = InfrastructureError;

    fn try_from(row: FileRow) -> Result<Self, Self::Error> {
        let status: FileStatus = row.status.parse().map_err(|_| {
            InfrastructureError::Database(format!("Invalid status: {}", row.status))
        })?;

        Ok(File::restore(
            FileId::from(row.id),
            row.original_name,
            row.storage_key,
            row.content_type,
            row.size_bytes,
            status,
            row.error_message,
            row.created_at,
            row.updated_at,
        ))
    }
}

/// ファイル読み取り操作
///
/// Reader Endpoint経由での読み取り操作
pub struct FileReadOperations;

impl FileReadOperations {
    /// IDでファイルを取得する
    pub async fn find_by_id<'e, E>(
        executor: E,
        id: &FileId,
    ) -> Result<Option<File>, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let row: Option<FileRow> = sqlx::query_as(
            "SELECT id, original_name, storage_key, content_type, size_bytes, status, error_message, created_at, updated_at FROM files WHERE id = $1",
        )
        .bind(id.as_uuid())
        .fetch_optional(executor)
        .await?;

        row.map(File::try_from).transpose()
    }

    /// 全ファイルを取得する
    pub async fn find_all<'e, E>(executor: E) -> Result<Vec<File>, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let rows: Vec<FileRow> = sqlx::query_as(
            "SELECT id, original_name, storage_key, content_type, size_bytes, status, error_message, created_at, updated_at FROM files ORDER BY created_at DESC",
        )
        .fetch_all(executor)
        .await?;

        rows.into_iter().map(File::try_from).collect()
    }

    /// ステータスでファイルを検索する
    pub async fn find_by_status<'e, E>(
        executor: E,
        status: FileStatus,
    ) -> Result<Vec<File>, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let rows: Vec<FileRow> = sqlx::query_as(
            "SELECT id, original_name, storage_key, content_type, size_bytes, status, error_message, created_at, updated_at FROM files WHERE status = $1 ORDER BY created_at DESC",
        )
        .bind(status.to_string())
        .fetch_all(executor)
        .await?;

        rows.into_iter().map(File::try_from).collect()
    }

    /// ページネーション付きでファイルを取得する
    pub async fn find_paginated<'e, E>(
        executor: E,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<File>, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let rows: Vec<FileRow> = sqlx::query_as(
            "SELECT id, original_name, storage_key, content_type, size_bytes, status, error_message, created_at, updated_at FROM files ORDER BY created_at DESC LIMIT $1 OFFSET $2",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(executor)
        .await?;

        rows.into_iter().map(File::try_from).collect()
    }

    /// ファイル数をカウントする
    pub async fn count<'e, E>(executor: E) -> Result<i64, InfrastructureError>
    where
        E: sqlx::PgExecutor<'e>,
    {
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM files")
            .fetch_one(executor)
            .await?;

        Ok(count)
    }
}
