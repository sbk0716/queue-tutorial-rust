//! Azure Queue Storage互換キューリポジトリ実装（Azure SDK使用）
//!
//! `Azuriteと互換性のある公式Azure` SDKベースの実装

use async_trait::async_trait;
use azure_storage::StorageCredentials;
use azure_storage_queues::{QueueServiceClientBuilder, prelude::*};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use chrono::Utc;

use domain::entities::{MessageType, QueueMessage};
use domain::error::DomainError;
use domain::repositories::QueueRepository;

/// Azure Queue Storage互換キューリポジトリ（SDK使用）
pub struct AzureQueueRepository {
    queue_client: QueueClient,
    visibility_timeout: u64,
}

impl AzureQueueRepository {
    /// 新しいAzure Queue Repositoryを作成（Azurite エミュレーター用）
    #[must_use]
    #[allow(clippy::needless_pass_by_value)]
    pub fn new(_endpoint_url: String, _account_name: String, queue_name: String) -> Self {
        // Azuriteエミュレーターモードを使用（127.0.0.1:10001）
        let queue_service_client = QueueServiceClientBuilder::emulator().build();
        let queue_client = queue_service_client.queue_client(&queue_name);

        Self {
            queue_client,
            visibility_timeout: 300,
        }
    }

    /// アカウントキーを指定して作成（カスタムエンドポイント用）
    #[allow(dead_code, clippy::needless_pass_by_value)]
    #[must_use]
    pub fn with_account_key(
        endpoint_url: String,
        account_name: String,
        queue_name: String,
        account_key: String,
    ) -> Self {
        let credentials = StorageCredentials::access_key(&account_name, account_key);

        // カスタムエンドポイント用の CloudLocation
        let cloud_location = azure_storage::CloudLocation::Custom {
            account: account_name,
            uri: endpoint_url,
        };

        let queue_service_client =
            QueueServiceClientBuilder::with_location(cloud_location, credentials).build();

        let queue_client = queue_service_client.queue_client(&queue_name);

        Self {
            queue_client,
            visibility_timeout: 300,
        }
    }

    /// Visibility timeoutを設定
    #[must_use]
    pub fn with_visibility_timeout(mut self, seconds: i32) -> Self {
        self.visibility_timeout = seconds as u64;
        self
    }
}

#[async_trait]
impl QueueRepository for AzureQueueRepository {
    async fn send(&self, message: &QueueMessage) -> Result<String, DomainError> {
        let body = serde_json::json!({
            "message_type": message.message_type,
            "payload": message.payload,
            "sent_at": message.sent_at.to_rfc3339(),
        });

        let message_text = body.to_string();

        let response = self
            .queue_client
            .put_message(message_text)
            .await
            .map_err(|e| DomainError::Queue(format!("Azure Queue send error: {e}")))?;

        let message_id = response.queue_message.message_id.to_string();

        tracing::debug!(message_id = %message_id, "Message sent to Azure Queue");

        Ok(message_id)
    }

    async fn receive(&self, max_messages: i32) -> Result<Vec<QueueMessage>, DomainError> {
        // max_messages must be between 1 and 32
        let num_messages = max_messages.clamp(1, 32) as u8;

        let response = self
            .queue_client
            .get_messages()
            .number_of_messages(num_messages)
            .visibility_timeout(std::time::Duration::from_secs(self.visibility_timeout))
            .await
            .map_err(|e| DomainError::Queue(format!("Azure Queue receive error: {e}")))?;

        let mut queue_messages = Vec::new();

        for msg in response.messages {
            // Base64デコード（Azure Queue Storageはメッセージをテキストで保存）
            let message_text = &msg.message_text;

            // 直接JSONとしてパースを試みる（Base64でない場合）
            let parsed: serde_json::Value = if let Ok(v) = serde_json::from_str(message_text) {
                v
            } else {
                // Base64デコードを試みる
                let decoded_bytes = BASE64
                    .decode(message_text)
                    .map_err(|e| DomainError::Queue(format!("Failed to decode Base64: {e}")))?;
                let decoded_body = String::from_utf8(decoded_bytes)
                    .map_err(|e| DomainError::Queue(format!("Invalid UTF-8: {e}")))?;
                serde_json::from_str(&decoded_body)
                    .map_err(|e| DomainError::Queue(format!("Failed to parse message: {e}")))?
            };

            tracing::debug!(body = %parsed, "Decoded message body");

            let message_type: MessageType = serde_json::from_value(parsed["message_type"].clone())
                .map_err(|e| DomainError::Queue(format!("Failed to parse message_type: {e}")))?;

            let payload = parsed["payload"].as_str().unwrap_or_default().to_string();

            // Azure Queue Storageでは receipt_handle = "message_id:pop_receipt" 形式で保存
            let receipt_handle = format!("{}:{}", msg.message_id, msg.pop_receipt);

            queue_messages.push(QueueMessage {
                message_id: Some(msg.message_id.to_string()),
                receipt_handle: Some(receipt_handle),
                message_type,
                payload,
                sent_at: Utc::now(),
                receive_count: msg.dequeue_count as u32,
            });
        }

        tracing::debug!(
            count = queue_messages.len(),
            "Messages received from Azure Queue"
        );

        Ok(queue_messages)
    }

    async fn delete(&self, receipt_handle: &str) -> Result<(), DomainError> {
        // receipt_handleから message_id と pop_receipt を分離
        // フォーマット: "message_id:pop_receipt"
        let parts: Vec<&str> = receipt_handle.splitn(2, ':').collect();
        if parts.len() != 2 {
            return Err(DomainError::Queue(format!(
                "Invalid receipt handle format: {receipt_handle}"
            )));
        }
        let message_id = parts[0];
        let pop_receipt_str = parts[1];

        // PopReceiptを構築（message_idとpop_receiptの両方が必要）
        let pop_receipt = PopReceipt::new(message_id, pop_receipt_str);

        self.queue_client
            .pop_receipt_client(pop_receipt)
            .delete()
            .await
            .map_err(|e| DomainError::Queue(format!("Azure Queue delete error: {e}")))?;

        tracing::debug!("Message deleted from Azure Queue");

        Ok(())
    }

    async fn change_visibility(
        &self,
        receipt_handle: &str,
        timeout_seconds: i32,
    ) -> Result<(), DomainError> {
        // receipt_handleから pop_receipt を取得
        let parts: Vec<&str> = receipt_handle.splitn(2, ':').collect();
        if parts.len() != 2 {
            return Err(DomainError::Queue(format!(
                "Invalid receipt handle format: {receipt_handle}"
            )));
        }
        let message_id = parts[0];
        let pop_receipt_str = parts[1];

        // PopReceiptを構築（message_idとpop_receiptの両方が必要）
        let pop_receipt = PopReceipt::new(message_id, pop_receipt_str);

        self.queue_client
            .pop_receipt_client(pop_receipt)
            .update(
                "", // empty message update
                std::time::Duration::from_secs(timeout_seconds as u64),
            )
            .await
            .map_err(|e| DomainError::Queue(format!("Azure Queue visibility error: {e}")))?;

        tracing::debug!(timeout = timeout_seconds, "Visibility timeout changed");

        Ok(())
    }
}
