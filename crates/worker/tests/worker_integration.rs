//! Worker統合テスト
//!
//! 実行前に以下が必要:
//! - docker compose up -d
//! - make migrate
//! - cargo run -p worker (別ターミナル)
//!
//! 実行: cargo test -p worker --test `worker_integration` -- --test-threads=1

use reqwest::Client;
use serde_json::Value;

fn worker_health_url() -> String {
    std::env::var("TEST_WORKER_HEALTH_URL").unwrap_or_else(|_| "http://localhost:8001".to_string())
}

/// Workerヘルスチェックテスト
#[tokio::test]
async fn test_worker_health_endpoint() {
    let client = Client::new();
    let url = format!("{}/health", worker_health_url());

    let response = client
        .get(&url)
        .send()
        .await
        .expect("Failed to get /health");
    assert_eq!(response.status(), 200);

    let body: Value = response.json().await.expect("Failed to parse JSON");
    assert_eq!(body["status"], "healthy");
    assert_eq!(body["service"], "worker");
}
