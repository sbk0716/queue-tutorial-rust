//! Worker状態（DI）
//!
//! # 設計判断: 同期関数について
//!
//! `WorkerState::new`は意図的に同期関数として実装しています。
//! ハンドラーの構築は設定値の保存のみで、非同期処理は不要なためです。
//! 詳細は [`infrastructure::providers`] のドキュメントを参照してください。

use std::sync::Arc;

use anyhow::Result;
use application::commands::{UpdateFileStatusHandler, UpdateTaskStatusHandler};
use domain::repositories::{QueueRepository, StorageRepository};
use infrastructure::database::DatabasePools;
use infrastructure::providers::Providers;
use shared::config::AppConfig;

/// Worker状態
#[derive(Clone)]
pub struct WorkerState {
    pub config: Arc<AppConfig>,
    pub queue: Arc<dyn QueueRepository>,
    pub storage: Arc<dyn StorageRepository>,
    pub update_task_status_handler: Arc<UpdateTaskStatusHandler>,
    pub update_file_status_handler: Arc<UpdateFileStatusHandler>,
}

impl WorkerState {
    /// `WorkerStateを構築する`
    #[allow(clippy::needless_pass_by_value, clippy::unnecessary_wraps)]
    pub fn new(config: AppConfig, db_pools: DatabasePools, providers: Providers) -> Result<Self> {
        let config = Arc::new(config);

        // Task Command Handlers（Writer Pool使用）
        let update_task_status_handler =
            Arc::new(UpdateTaskStatusHandler::new(db_pools.writer.clone()));

        // File Command Handlers（Writer Pool使用）
        let update_file_status_handler =
            Arc::new(UpdateFileStatusHandler::new(db_pools.writer.clone()));

        Ok(Self {
            config,
            queue: providers.queue,
            storage: providers.storage,
            update_task_status_handler,
            update_file_status_handler,
        })
    }
}
