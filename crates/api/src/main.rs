//! API Server - REST APIエントリポイント

mod error;
mod middleware;
mod routes;
mod state;

use tokio::net::TcpListener;

use infrastructure::database::DatabasePools;
use infrastructure::providers::Providers;
use shared::config::AppConfig;
use shared::telemetry::init_telemetry;

use routes::create_router;
use state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 1. 設定読み込み
    let config = AppConfig::load()?;

    // 2. テレメトリ初期化
    init_telemetry(&config)?;

    tracing::info!(
        env = %config.env,
        "Starting API Server"
    );

    // 3. DB接続（Writer/Reader分離）
    let db_pools = DatabasePools::new(&config.database).await?;
    db_pools.test_connections().await?;
    tracing::info!("Database connected");

    // 4. プロバイダー作成（Queue, Storage）
    let providers = Providers::from_config(&config)?;

    // 5. AppState構築
    let state = AppState::new(config.clone(), db_pools, providers)?;

    // 6. ルーター構築
    let app = create_router(state, &config);

    // 7. サーバー起動
    let addr = format!("{}:{}", config.api.host, config.api.port);
    let listener = TcpListener::bind(&addr).await?;

    tracing::info!(address = %addr, "API Server listening");

    axum::serve(listener, app).await?;

    Ok(())
}
