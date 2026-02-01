//! API統合テスト
//!
//! 実行前に以下が必要:
//! - docker compose up -d
//! - make migrate
//! - cargo run -p api (別ターミナル)
//!
//! 実行: cargo test -p api --test `api_integration` -- --test-threads=1

use reqwest::Client;
use serde_json::{Value, json};

/// テスト用HTTPクライアント
struct TestClient {
    client: Client,
    base_url: String,
}

impl TestClient {
    fn new(base_url: &str) -> Self {
        Self {
            client: Client::new(),
            base_url: base_url.to_string(),
        }
    }

    async fn get(&self, path: &str) -> reqwest::Result<reqwest::Response> {
        self.client
            .get(format!("{}{}", self.base_url, path))
            .send()
            .await
    }

    async fn post(&self, path: &str, body: &Value) -> reqwest::Result<reqwest::Response> {
        self.client
            .post(format!("{}{}", self.base_url, path))
            .json(body)
            .send()
            .await
    }

    async fn put(&self, path: &str, body: &Value) -> reqwest::Result<reqwest::Response> {
        self.client
            .put(format!("{}{}", self.base_url, path))
            .json(body)
            .send()
            .await
    }

    async fn delete(&self, path: &str) -> reqwest::Result<reqwest::Response> {
        self.client
            .delete(format!("{}{}", self.base_url, path))
            .send()
            .await
    }
}

fn api_base_url() -> String {
    std::env::var("TEST_API_URL").unwrap_or_else(|_| "http://localhost:8000".to_string())
}

/// ヘルスチェックテスト
#[tokio::test]
async fn test_health_endpoint() {
    let client = TestClient::new(&api_base_url());

    let response = client.get("/health").await.expect("Failed to get /health");
    assert_eq!(response.status(), 200);

    let body: Value = response.json().await.expect("Failed to parse JSON");
    assert_eq!(body["status"], "healthy");
    assert_eq!(body["service"], "api");
}

/// タスク作成テスト
#[tokio::test]
async fn test_create_task() {
    let client = TestClient::new(&api_base_url());

    let response = client
        .post(
            "/tasks",
            &json!({
                "title": "Test Task",
                "description": "This is a test task"
            }),
        )
        .await
        .expect("Failed to create task");

    assert_eq!(response.status(), 201);

    let body: Value = response.json().await.expect("Failed to parse JSON");
    assert!(body["id"].is_string());
    assert_eq!(body["title"], "Test Task");
    assert_eq!(body["description"], "This is a test task");
    assert_eq!(body["status"], "pending");
}

/// タスク一覧取得テスト
#[tokio::test]
async fn test_list_tasks() {
    let client = TestClient::new(&api_base_url());

    let response = client.get("/tasks").await.expect("Failed to get /tasks");
    assert_eq!(response.status(), 200);

    let body: Value = response.json().await.expect("Failed to parse JSON");
    assert!(body["items"].is_array());
    assert!(body["total"].is_number());
}

/// タスク取得テスト（存在するタスク）
#[tokio::test]
async fn test_get_task() {
    let client = TestClient::new(&api_base_url());

    // まずタスクを作成
    let create_response = client
        .post(
            "/tasks",
            &json!({
                "title": "Task to Get"
            }),
        )
        .await
        .expect("Failed to create task");

    let created: Value = create_response.json().await.unwrap();
    let task_id = created["id"].as_str().unwrap();

    // 作成したタスクを取得
    let response = client
        .get(&format!("/tasks/{task_id}"))
        .await
        .expect("Failed to get task");

    assert_eq!(response.status(), 200);

    let body: Value = response.json().await.expect("Failed to parse JSON");
    assert_eq!(body["id"], task_id);
    assert_eq!(body["title"], "Task to Get");
}

/// タスク取得テスト（存在しないタスク）
#[tokio::test]
async fn test_get_task_not_found() {
    let client = TestClient::new(&api_base_url());

    let response = client
        .get("/tasks/00000000-0000-0000-0000-000000000000")
        .await
        .expect("Failed to get task");

    assert_eq!(response.status(), 404);
}

/// タスクステータス更新テスト
#[tokio::test]
async fn test_update_task_status() {
    let client = TestClient::new(&api_base_url());

    // まずタスクを作成
    let create_response = client
        .post(
            "/tasks",
            &json!({
                "title": "Task to Update"
            }),
        )
        .await
        .expect("Failed to create task");

    let created: Value = create_response.json().await.unwrap();
    let task_id = created["id"].as_str().unwrap();

    // ステータスを更新
    let response = client
        .put(
            &format!("/tasks/{task_id}/status"),
            &json!({
                "status": "processing"
            }),
        )
        .await
        .expect("Failed to update task status");

    assert_eq!(response.status(), 200);

    let body: Value = response.json().await.expect("Failed to parse JSON");
    assert_eq!(body["status"], "processing");
}

/// タスク削除テスト
#[tokio::test]
async fn test_delete_task() {
    let client = TestClient::new(&api_base_url());

    // まずタスクを作成
    let create_response = client
        .post(
            "/tasks",
            &json!({
                "title": "Task to Delete"
            }),
        )
        .await
        .expect("Failed to create task");

    let created: Value = create_response.json().await.unwrap();
    let task_id = created["id"].as_str().unwrap();

    // タスクを削除
    let delete_response = client
        .delete(&format!("/tasks/{task_id}"))
        .await
        .expect("Failed to delete task");

    assert_eq!(delete_response.status(), 204);

    // 削除後は404になるはず
    let get_response = client
        .get(&format!("/tasks/{task_id}"))
        .await
        .expect("Failed to get task");

    assert_eq!(get_response.status(), 404);
}

/// バリデーションエラーテスト
#[tokio::test]
async fn test_create_task_validation_error() {
    let client = TestClient::new(&api_base_url());

    // タイトルなしでタスク作成
    let response = client
        .post(
            "/tasks",
            &json!({
                "title": ""
            }),
        )
        .await
        .expect("Failed to create task");

    assert_eq!(response.status(), 400);
}
