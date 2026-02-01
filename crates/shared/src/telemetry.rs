//! テレメトリ（ロギング・トレーシング）

use anyhow::Result;
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

use crate::config::AppConfig;

/// テレメトリを初期化する
pub fn init_telemetry(config: &AppConfig) -> Result<()> {
    let env_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(&config.log_level));

    let subscriber = tracing_subscriber::registry().with(env_filter);

    match config.log_format.as_str() {
        "json" => {
            subscriber.with(fmt::layer().json()).try_init()?;
        }
        _ => {
            subscriber.with(fmt::layer().pretty()).try_init()?;
        }
    }

    tracing::info!(
        env = %config.env,
        log_level = %config.log_level,
        log_format = %config.log_format,
        "Telemetry initialized"
    );

    Ok(())
}
