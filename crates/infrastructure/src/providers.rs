//! プロバイダーファクトリ
//!
//! 設定に基づいてAWS/Azureプロバイダーを切り替える。
//!
//! # 設計判断: 同期関数について
//!
//! `from_config`は意図的に同期関数（`fn`）として実装しています。
//!
//! - **遅延初期化パターン**: リポジトリの構築時は設定値を保存するのみで、
//!   実際のネットワーク接続は`send()`/`receive()`等の使用時に行われる
//! - **YAGNI原則**: 現時点で非同期処理が不要なため、`async`によるオーバーヘッド
//!   （コンパイル時のステートマシン生成、呼び出し側の`.await`要求）を避ける
//! - **変更容易性**: 内部APIのため、将来`async`が必要になった場合の変更コストは最小限
//!
//! 参考: <https://rust-lang.github.io/rust-clippy/master/index.html#unused_async>

use std::sync::Arc;

use anyhow::{Result, anyhow};
use domain::repositories::{QueueRepository, StorageRepository};
use shared::config::AppConfig;

use crate::queue::{AzureQueueRepository, SqsQueueRepository};
use crate::storage::{AzureBlobStorageRepository, S3StorageRepository};

/// プロバイダー（各外部サービスへの接続）
#[derive(Clone)]
pub struct Providers {
    pub queue: Arc<dyn QueueRepository>,
    pub storage: Arc<dyn StorageRepository>,
}

impl Providers {
    /// 設定からプロバイダーを作成する
    pub fn from_config(config: &AppConfig) -> Result<Self> {
        let queue = Self::create_queue_provider(config)?;
        let storage = Self::create_storage_provider(config)?;

        Ok(Self { queue, storage })
    }

    /// キュープロバイダーを作成する
    fn create_queue_provider(config: &AppConfig) -> Result<Arc<dyn QueueRepository>> {
        match config.queue.provider.as_str() {
            "aws" => {
                let endpoint_url = config
                    .queue
                    .aws
                    .endpoint_url
                    .clone()
                    .unwrap_or_else(|| "http://localhost:4566".to_string());

                let queue_url = config
                    .queue
                    .aws
                    .task_queue_url
                    .clone()
                    .unwrap_or_else(|| format!("{endpoint_url}/000000000000/task-queue"));

                let repo = SqsQueueRepository::new(endpoint_url, queue_url)
                    .with_visibility_timeout(config.worker.visibility_timeout_secs as i32);

                tracing::info!("Queue provider: AWS SQS (HTTP)");
                Ok(Arc::new(repo))
            }
            "azure" => {
                let endpoint_url = config
                    .queue
                    .azure
                    .connection_string
                    .clone()
                    .unwrap_or_else(|| "http://127.0.0.1:10001".to_string());

                let account_name = config
                    .queue
                    .azure
                    .account_name
                    .clone()
                    .unwrap_or_else(|| "devstoreaccount1".to_string());

                let queue_name = config
                    .queue
                    .azure
                    .task_queue_name
                    .clone()
                    .unwrap_or_else(|| "task-queue".to_string());

                let repo = AzureQueueRepository::new(endpoint_url, account_name, queue_name)
                    .with_visibility_timeout(config.worker.visibility_timeout_secs as i32);

                tracing::info!("Queue provider: Azure Queue Storage (HTTP)");
                Ok(Arc::new(repo))
            }
            provider => Err(anyhow!("Unknown queue provider: {provider}")),
        }
    }

    /// ストレージプロバイダーを作成する
    fn create_storage_provider(config: &AppConfig) -> Result<Arc<dyn StorageRepository>> {
        match config.storage.provider.as_str() {
            "aws" => {
                let endpoint_url = config
                    .storage
                    .aws
                    .endpoint_url
                    .clone()
                    .unwrap_or_else(|| "http://localhost:4566".to_string());

                let bucket = config
                    .storage
                    .aws
                    .bucket_name
                    .clone()
                    .unwrap_or_else(|| "uploads".to_string());

                let repo = S3StorageRepository::new(endpoint_url, bucket);

                tracing::info!("Storage provider: AWS S3 (HTTP)");
                Ok(Arc::new(repo))
            }
            "azure" => {
                let endpoint_url = config
                    .storage
                    .azure
                    .connection_string
                    .clone()
                    .unwrap_or_else(|| "http://127.0.0.1:10000".to_string());

                let account_name = config
                    .storage
                    .azure
                    .account_name
                    .clone()
                    .unwrap_or_else(|| "devstoreaccount1".to_string());

                let container = config
                    .storage
                    .azure
                    .container_name
                    .clone()
                    .unwrap_or_else(|| "uploads".to_string());

                let repo = AzureBlobStorageRepository::new(endpoint_url, account_name, container);

                tracing::info!("Storage provider: Azure Blob Storage (HTTP)");
                Ok(Arc::new(repo))
            }
            provider => Err(anyhow!("Unknown storage provider: {provider}")),
        }
    }
}
