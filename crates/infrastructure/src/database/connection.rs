//! データベース接続プール
//!
//! Aurora Reader/Writer分離対応

use shared::config::DatabaseConfig;
use sqlx::postgres::{PgPool, PgPoolOptions};
use std::time::Duration;
use thiserror::Error;

/// データベース接続エラー
#[derive(Debug, Error)]
pub enum DatabaseError {
    #[error("Connection error: {0}")]
    Connection(#[from] sqlx::Error),

    #[error("Configuration error: {0}")]
    Config(String),
}

/// データベース接続プール（Writer/Reader分離）
#[derive(Clone)]
pub struct DatabasePools {
    /// Writer接続（INSERT/UPDATE/DELETE用）
    pub writer: PgPool,
    /// Reader接続（SELECT用）
    pub reader: PgPool,
}

impl DatabasePools {
    /// 接続プールを作成する
    pub async fn new(config: &DatabaseConfig) -> Result<Self, DatabaseError> {
        // Writer接続プール
        let writer = PgPoolOptions::new()
            .max_connections(config.writer.max_connections)
            .min_connections(config.writer.min_connections)
            .acquire_timeout(Duration::from_secs(config.writer.acquire_timeout_secs))
            .idle_timeout(Duration::from_secs(config.writer.idle_timeout_secs))
            .max_lifetime(Duration::from_secs(config.writer.max_lifetime_secs))
            .connect(&config.writer.url)
            .await?;

        // Reader接続プール
        let reader = PgPoolOptions::new()
            .max_connections(config.reader.max_connections)
            .min_connections(config.reader.min_connections)
            .acquire_timeout(Duration::from_secs(config.reader.acquire_timeout_secs))
            .idle_timeout(Duration::from_secs(config.reader.idle_timeout_secs))
            .max_lifetime(Duration::from_secs(config.reader.max_lifetime_secs))
            .connect(&config.reader.url)
            .await?;

        // ローカル環境では同じURLを使用
        if config.writer.url == config.reader.url {
            tracing::info!("Database: Single endpoint mode (local/development)");
        } else {
            tracing::info!("Database: Writer/Reader separation mode (production)");
        }

        tracing::info!(
            writer_max = config.writer.max_connections,
            reader_max = config.reader.max_connections,
            "Database pools created"
        );

        Ok(Self { writer, reader })
    }

    /// 接続をテストする
    pub async fn test_connections(&self) -> Result<(), DatabaseError> {
        sqlx::query("SELECT 1").execute(&self.writer).await?;

        sqlx::query("SELECT 1").execute(&self.reader).await?;

        Ok(())
    }
}
