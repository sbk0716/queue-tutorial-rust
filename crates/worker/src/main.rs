//! Worker - キューコンシューマーエントリポイント

use std::sync::Arc;

use domain::entities::MessageType;
use infrastructure::database::DatabasePools;
use infrastructure::providers::Providers;
use shared::config::AppConfig;
use shared::telemetry::init_telemetry;

use worker::{
    FileProcessor, ProcessorRegistry, QueuePoller, TaskProcessor, WorkerState, start_health_server,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 1. 設定読み込み
    let config = AppConfig::load()?;

    // 2. テレメトリ初期化
    init_telemetry(&config)?;

    tracing::info!(
        env = %config.env,
        "Starting Worker"
    );

    // 3. DB接続（Writer/Reader分離）
    let db_pools = DatabasePools::new(&config.database).await?;
    db_pools.test_connections().await?;
    tracing::info!("Database connected");

    // 4. プロバイダー作成（Queue, Storage）
    let providers = Providers::from_config(&config)?;

    // 5. WorkerState構築
    let state = WorkerState::new(config.clone(), db_pools, providers.clone())?;

    // 6. プロセッサ登録
    let mut processor_registry = ProcessorRegistry::new();

    // TaskCreatedメッセージ用プロセッサ
    let task_processor = TaskProcessor::new(state.update_task_status_handler.clone());
    processor_registry.register(MessageType::TaskCreated, Arc::new(task_processor));

    // FileUploadedメッセージ用プロセッサ
    let file_processor = FileProcessor::new(
        state.update_file_status_handler.clone(),
        state.storage.clone(),
    );
    processor_registry.register(MessageType::FileUploaded, Arc::new(file_processor));

    tracing::info!("Processor registry initialized");

    // 7. ヘルスチェックサーバーを別タスクで起動
    let health_port = config.health.port;
    tokio::spawn(async move {
        if let Err(e) = start_health_server(health_port).await {
            tracing::error!(error = %e, "Health server failed");
        }
    });

    // 8. QueuePollerでポーリング開始
    let poller = QueuePoller::new(
        state.queue.clone(),
        processor_registry,
        config.worker.clone(),
    );

    tracing::info!(
        batch_size = config.worker.batch_size,
        max_retries = config.worker.max_retries,
        "Worker ready, starting queue polling"
    );

    poller.run().await?;

    Ok(())
}
