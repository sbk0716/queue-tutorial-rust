//! アプリケーション状態（DI）
//!
//! # 設計判断: 同期関数について
//!
//! `AppState::new`は意図的に同期関数として実装しています。
//! ハンドラーの構築は設定値の保存のみで、非同期処理は不要なためです。
//! 詳細は [`infrastructure::providers`] のドキュメントを参照してください。

use std::sync::Arc;

use anyhow::Result;
use application::commands::{
    CreateFileHandler, CreateTaskHandler, DeleteTaskHandler, UpdateTaskStatusHandler,
};
use application::queries::{GetFileHandler, GetTaskHandler, ListFilesHandler, ListTasksHandler};
use infrastructure::database::DatabasePools;
use infrastructure::providers::Providers;
use shared::config::AppConfig;

/// アプリケーション状態
#[derive(Clone)]
pub struct AppState {
    /// 設定（ミドルウェア等で使用予定）
    #[allow(dead_code)]
    pub config: Arc<AppConfig>,
    // Task Command Handlers
    pub create_task_handler: Arc<CreateTaskHandler>,
    pub update_task_status_handler: Arc<UpdateTaskStatusHandler>,
    pub delete_task_handler: Arc<DeleteTaskHandler>,
    // Task Query Handlers
    pub get_task_handler: Arc<GetTaskHandler>,
    pub list_tasks_handler: Arc<ListTasksHandler>,
    // File Command Handlers
    pub create_file_handler: Arc<CreateFileHandler>,
    // File Query Handlers
    pub get_file_handler: Arc<GetFileHandler>,
    pub list_files_handler: Arc<ListFilesHandler>,
}

impl AppState {
    /// `AppStateを構築する`
    #[allow(clippy::needless_pass_by_value, clippy::unnecessary_wraps)]
    pub fn new(config: AppConfig, db_pools: DatabasePools, providers: Providers) -> Result<Self> {
        let config = Arc::new(config);

        // Task Command Handlers（Writer Pool使用）
        let create_task_handler = Arc::new(CreateTaskHandler::new(
            db_pools.writer.clone(),
            providers.queue.clone(),
        ));
        let update_task_status_handler =
            Arc::new(UpdateTaskStatusHandler::new(db_pools.writer.clone()));
        let delete_task_handler = Arc::new(DeleteTaskHandler::new(db_pools.writer.clone()));

        // Task Query Handlers（Reader Pool使用）
        let get_task_handler = Arc::new(GetTaskHandler::new(db_pools.reader.clone()));
        let list_tasks_handler = Arc::new(ListTasksHandler::new(db_pools.reader.clone()));

        // File Command Handlers（Writer Pool使用）
        let create_file_handler = Arc::new(CreateFileHandler::new(
            db_pools.writer.clone(),
            providers.storage.clone(),
            providers.queue.clone(),
        ));

        // File Query Handlers（Reader Pool使用）
        let get_file_handler = Arc::new(GetFileHandler::new(db_pools.reader.clone()));
        let list_files_handler = Arc::new(ListFilesHandler::new(db_pools.reader.clone()));

        Ok(Self {
            config,
            create_task_handler,
            update_task_status_handler,
            delete_task_handler,
            get_task_handler,
            list_tasks_handler,
            create_file_handler,
            get_file_handler,
            list_files_handler,
        })
    }
}
