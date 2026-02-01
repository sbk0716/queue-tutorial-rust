//! 設定管理
//!
//! .env ファイルと YAML ファイルから設定を読み込みます。
//!
//! ## 優先順位
//!
//! 1. `APP__xxx` 環境変数（.env またはシェルから）
//! 2. `CONFIG_PATH` で指定した YAML ファイル（デフォルト: `config/local.yaml`）
//!
//! ## 使用例
//!
//! ```bash
//! # デフォルト（config/local.yaml）
//! cargo run -p api
//!
//! # Azurite 使用
//! CONFIG_PATH=config/local-azure.yaml cargo run -p api
//!
//! # .env で個別設定を上書き
//! cp .env.example .env
//! # .env を編集
//! cargo run -p api
//! ```

use config::{Config, ConfigError, Environment, File};
use serde::Deserialize;

/// アプリケーション全体の設定
#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    /// 環境（local, development, staging, production）
    pub env: String,
    /// ログレベル
    pub log_level: String,
    /// ログフォーマット（pretty, json）
    pub log_format: String,
    /// データベース設定
    pub database: DatabaseConfig,
    /// キュー設定
    pub queue: QueueConfig,
    /// ストレージ設定
    pub storage: StorageConfig,
    /// API設定
    #[serde(default)]
    pub api: ApiConfig,
    /// Worker設定
    #[serde(default)]
    pub worker: WorkerConfig,
    /// ヘルスチェック設定
    #[serde(default)]
    pub health: HealthConfig,
}

/// データベース設定（Writer/Reader分離対応）
#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    /// Writer（書き込み用）設定
    pub writer: DatabasePoolConfig,
    /// Reader（読み取り用）設定
    pub reader: DatabasePoolConfig,
}

/// データベース接続プール設定
#[derive(Debug, Clone, Deserialize)]
pub struct DatabasePoolConfig {
    /// 接続URL
    pub url: String,
    /// 最大接続数
    #[serde(default = "default_max_connections")]
    pub max_connections: u32,
    /// 最小接続数
    #[serde(default = "default_min_connections")]
    pub min_connections: u32,
    /// 接続タイムアウト（秒）
    #[serde(default = "default_acquire_timeout")]
    pub acquire_timeout_secs: u64,
    /// アイドルタイムアウト（秒）
    #[serde(default = "default_idle_timeout")]
    pub idle_timeout_secs: u64,
    /// 接続の最大生存時間（秒）
    #[serde(default = "default_max_lifetime")]
    pub max_lifetime_secs: u64,
}

/// キュー設定
#[derive(Debug, Clone, Deserialize)]
pub struct QueueConfig {
    /// プロバイダー（aws, azure）
    pub provider: String,
    /// AWS SQS設定
    #[serde(default)]
    pub aws: AwsQueueConfig,
    /// Azure Queue設定
    #[serde(default)]
    pub azure: AzureQueueConfig,
}

/// AWS SQS設定
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AwsQueueConfig {
    /// AWSリージョン
    #[serde(default = "default_aws_region")]
    pub region: String,
    /// エンドポイントURL（LocalStack用）
    pub endpoint_url: Option<String>,
    /// タスクキューURL
    pub task_queue_url: Option<String>,
    /// ファイルキューURL
    pub file_queue_url: Option<String>,
}

/// Azure Queue設定
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AzureQueueConfig {
    /// ストレージアカウント名
    pub account_name: Option<String>,
    /// アカウントキー
    pub account_key: Option<String>,
    /// 接続文字列
    pub connection_string: Option<String>,
    /// タスクキュー名
    pub task_queue_name: Option<String>,
    /// ファイルキュー名
    pub file_queue_name: Option<String>,
}

/// ストレージ設定
#[derive(Debug, Clone, Deserialize)]
pub struct StorageConfig {
    /// プロバイダー（aws, azure）
    pub provider: String,
    /// AWS S3設定
    #[serde(default)]
    pub aws: AwsStorageConfig,
    /// Azure Blob設定
    #[serde(default)]
    pub azure: AzureStorageConfig,
}

/// AWS S3設定
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AwsStorageConfig {
    /// AWSリージョン
    #[serde(default = "default_aws_region")]
    pub region: String,
    /// エンドポイントURL（LocalStack用）
    pub endpoint_url: Option<String>,
    /// バケット名
    pub bucket_name: Option<String>,
}

/// Azure Blob設定
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AzureStorageConfig {
    /// ストレージアカウント名
    pub account_name: Option<String>,
    /// アカウントキー
    pub account_key: Option<String>,
    /// 接続文字列
    pub connection_string: Option<String>,
    /// コンテナ名
    pub container_name: Option<String>,
}

/// API設定
#[derive(Debug, Clone, Deserialize)]
pub struct ApiConfig {
    /// ホスト
    #[serde(default = "default_host")]
    pub host: String,
    /// ポート
    #[serde(default = "default_api_port")]
    pub port: u16,
    /// リクエストタイムアウト（秒）
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
    /// リクエストボディサイズ上限（バイト）
    #[serde(default = "default_body_limit_bytes")]
    pub body_limit_bytes: usize,
    /// CORS設定
    #[serde(default)]
    pub cors: CorsConfig,
}

/// CORS設定
#[derive(Debug, Clone, Deserialize)]
pub struct CorsConfig {
    /// 許可するオリジン（空の場合はすべて許可）
    #[serde(default)]
    pub allowed_origins: Vec<String>,
    /// 許可するメソッド（空の場合はすべて許可）
    #[serde(default)]
    pub allowed_methods: Vec<String>,
    /// 許可するヘッダー（空の場合はすべて許可）
    #[serde(default)]
    pub allowed_headers: Vec<String>,
    /// 認証情報を許可するか
    #[serde(default)]
    pub allow_credentials: bool,
    /// プリフライトリクエストのキャッシュ時間（秒）
    #[serde(default = "default_cors_max_age")]
    pub max_age_secs: u64,
}

impl Default for CorsConfig {
    fn default() -> Self {
        Self {
            allowed_origins: vec![],
            allowed_methods: vec![],
            allowed_headers: vec![],
            allow_credentials: false,
            max_age_secs: default_cors_max_age(),
        }
    }
}

/// Worker設定
#[derive(Debug, Clone, Deserialize)]
pub struct WorkerConfig {
    /// 最大同時実行数
    #[serde(default = "default_max_concurrent")]
    pub max_concurrent: usize,
    /// 最大リトライ回数
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    /// Visibility Timeout（秒）
    #[serde(default = "default_visibility_timeout")]
    pub visibility_timeout_secs: u32,
    /// ベース待機時間（ミリ秒）
    #[serde(default = "default_base_delay")]
    pub base_delay_ms: u64,
    /// 最大待機時間（ミリ秒）
    #[serde(default = "default_max_delay")]
    pub max_delay_ms: u64,
    /// バッチサイズ
    #[serde(default = "default_batch_size")]
    pub batch_size: i32,
}

/// ヘルスチェック設定
#[derive(Debug, Clone, Deserialize)]
pub struct HealthConfig {
    /// ポート
    #[serde(default = "default_health_port")]
    pub port: u16,
}

// デフォルト値関数
fn default_max_connections() -> u32 {
    10
}
fn default_min_connections() -> u32 {
    1
}
fn default_acquire_timeout() -> u64 {
    30
}
fn default_idle_timeout() -> u64 {
    600
}
fn default_max_lifetime() -> u64 {
    1800
}
fn default_aws_region() -> String {
    "ap-northeast-1".to_string()
}
fn default_host() -> String {
    "0.0.0.0".to_string()
}
fn default_api_port() -> u16 {
    8000
}
fn default_timeout_secs() -> u64 {
    30
}
fn default_body_limit_bytes() -> usize {
    10 * 1024 * 1024 // 10MB
}
fn default_health_port() -> u16 {
    8001
}
fn default_max_concurrent() -> usize {
    10
}
fn default_max_retries() -> u32 {
    3
}
fn default_visibility_timeout() -> u32 {
    300
}
fn default_base_delay() -> u64 {
    100
}
fn default_max_delay() -> u64 {
    30000
}
fn default_batch_size() -> i32 {
    10
}
fn default_cors_max_age() -> u64 {
    3600
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            host: default_host(),
            port: default_api_port(),
            timeout_secs: default_timeout_secs(),
            body_limit_bytes: default_body_limit_bytes(),
            cors: CorsConfig::default(),
        }
    }
}

impl Default for WorkerConfig {
    fn default() -> Self {
        Self {
            max_concurrent: default_max_concurrent(),
            max_retries: default_max_retries(),
            visibility_timeout_secs: default_visibility_timeout(),
            base_delay_ms: default_base_delay(),
            max_delay_ms: default_max_delay(),
            batch_size: default_batch_size(),
        }
    }
}

impl Default for HealthConfig {
    fn default() -> Self {
        Self {
            port: default_health_port(),
        }
    }
}

impl AppConfig {
    /// 設定を読み込む
    ///
    /// ## 優先順位
    ///
    /// 1. `APP__xxx` 環境変数（.env またはシェルから）
    /// 2. `CONFIG_PATH` で指定した YAML ファイル（デフォルト: `config/local.yaml`）
    ///
    /// ## 環境変数
    ///
    /// - `CONFIG_PATH`: 読み込む YAML ファイルのパス（例: `config/local-azure.yaml`）
    /// - `APP__xxx`: 設定値の上書き（例: `APP__LOG_LEVEL=trace`）
    pub fn load() -> Result<Self, ConfigError> {
        // .env ファイルがあれば読み込み（なくてもエラーにしない）
        dotenvy::dotenv().ok();

        // CONFIG_PATH 環境変数で YAML ファイルを指定可能
        let config_path =
            std::env::var("CONFIG_PATH").unwrap_or_else(|_| "config/local.yaml".to_string());

        let config = Config::builder()
            // 指定された設定ファイル
            .add_source(File::with_name(&config_path).required(true))
            // 環境変数で上書き（APP__ プレフィックス、__ 区切り）
            .add_source(
                Environment::with_prefix("APP")
                    .separator("__")
                    .try_parsing(true),
            )
            .build()?;

        config.try_deserialize()
    }

    /// ローカル環境かどうか
    #[must_use]
    pub fn is_local(&self) -> bool {
        self.env == "local"
    }

    /// 本番環境かどうか
    #[must_use]
    pub fn is_production(&self) -> bool {
        self.env == "production"
    }

    /// Writer/Readerが同一エンドポイントかどうか
    #[must_use]
    pub fn uses_single_db_endpoint(&self) -> bool {
        self.database.writer.url == self.database.reader.url
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_values() {
        let api = ApiConfig::default();
        assert_eq!(api.host, "0.0.0.0");
        assert_eq!(api.port, 8000);
        assert_eq!(api.timeout_secs, 30);
        assert_eq!(api.body_limit_bytes, 10 * 1024 * 1024);

        let worker = WorkerConfig::default();
        assert_eq!(worker.max_concurrent, 10);
        assert_eq!(worker.max_retries, 3);
    }
}
