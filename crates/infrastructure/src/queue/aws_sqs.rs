//! AWS SQS互換キューリポジトリ実装（reqwestベース）
//!
//! `LocalStackと互換性のあるHTTP` REST API実装

use async_trait::async_trait;
use chrono::Utc;
use reqwest::Client;

use domain::entities::{MessageType, QueueMessage};
use domain::error::DomainError;
use domain::repositories::QueueRepository;

/// SQS互換キューリポジトリ（HTTPベース）
pub struct SqsQueueRepository {
    client: Client,
    endpoint_url: String,
    queue_url: String,
    visibility_timeout: i32,
    wait_time_seconds: i32,
}

impl SqsQueueRepository {
    #[must_use]
    pub fn new(endpoint_url: String, queue_url: String) -> Self {
        Self {
            client: Client::new(),
            endpoint_url,
            queue_url,
            visibility_timeout: 300,
            wait_time_seconds: 20,
        }
    }

    #[must_use]
    pub fn with_visibility_timeout(mut self, seconds: i32) -> Self {
        self.visibility_timeout = seconds;
        self
    }

    #[must_use]
    pub fn with_wait_time(mut self, seconds: i32) -> Self {
        self.wait_time_seconds = seconds;
        self
    }

    /// SQS API呼び出し
    async fn call_sqs(&self, action: &str, params: &[(&str, &str)]) -> Result<String, DomainError> {
        let mut form_params: Vec<(&str, &str)> =
            vec![("Action", action), ("Version", "2012-11-05")];
        form_params.extend_from_slice(params);

        let response = self
            .client
            .post(&self.endpoint_url)
            .form(&form_params)
            .send()
            .await
            .map_err(|e| DomainError::Queue(format!("HTTP error: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(DomainError::Queue(format!("SQS error: {status} - {body}")));
        }

        response
            .text()
            .await
            .map_err(|e| DomainError::Queue(format!("Response error: {e}")))
    }
}

#[async_trait]
impl QueueRepository for SqsQueueRepository {
    async fn send(&self, message: &QueueMessage) -> Result<String, DomainError> {
        let body = serde_json::json!({
            "message_type": message.message_type,
            "payload": message.payload,
            "sent_at": message.sent_at.to_rfc3339(),
        });

        let body_str = body.to_string();
        let params = [
            ("QueueUrl", self.queue_url.as_str()),
            ("MessageBody", body_str.as_str()),
        ];

        let response = self.call_sqs("SendMessage", &params).await?;

        // XMLからMessageIdを抽出（簡易パース）
        let message_id = extract_xml_value(&response, "MessageId")
            .unwrap_or_else(|| format!("msg-{}", Utc::now().timestamp_millis()));

        tracing::debug!(message_id = %message_id, "Message sent to SQS");

        Ok(message_id)
    }

    async fn receive(&self, max_messages: i32) -> Result<Vec<QueueMessage>, DomainError> {
        let max_str = max_messages.to_string();
        let visibility_str = self.visibility_timeout.to_string();
        let wait_str = self.wait_time_seconds.to_string();

        let params = [
            ("QueueUrl", self.queue_url.as_str()),
            ("MaxNumberOfMessages", max_str.as_str()),
            ("VisibilityTimeout", visibility_str.as_str()),
            ("WaitTimeSeconds", wait_str.as_str()),
            ("AttributeName", "ApproximateReceiveCount"),
        ];

        let response = self.call_sqs("ReceiveMessage", &params).await?;

        tracing::debug!(response = %response, "SQS ReceiveMessage response");

        // XMLから複数メッセージを抽出
        let mut queue_messages = Vec::new();
        let messages = extract_xml_messages(&response);

        for msg in messages {
            if let (Some(body), Some(receipt_handle)) = (msg.body, msg.receipt_handle) {
                // XML実体参照をデコード
                let decoded_body = decode_xml_entities(&body);
                tracing::debug!(body = %decoded_body, "Decoded message body");

                let parsed: serde_json::Value = serde_json::from_str(&decoded_body)
                    .map_err(|e| DomainError::Queue(format!("Failed to parse message: {e}")))?;

                let message_type: MessageType =
                    serde_json::from_value(parsed["message_type"].clone()).map_err(|e| {
                        DomainError::Queue(format!("Failed to parse message_type: {e}"))
                    })?;

                let payload = parsed["payload"].as_str().unwrap_or_default().to_string();

                queue_messages.push(QueueMessage {
                    message_id: msg.message_id,
                    receipt_handle: Some(receipt_handle),
                    message_type,
                    payload,
                    sent_at: Utc::now(),
                    receive_count: msg.receive_count.unwrap_or(1),
                });
            }
        }

        tracing::debug!(count = queue_messages.len(), "Messages received from SQS");

        Ok(queue_messages)
    }

    async fn delete(&self, receipt_handle: &str) -> Result<(), DomainError> {
        let params = [
            ("QueueUrl", self.queue_url.as_str()),
            ("ReceiptHandle", receipt_handle),
        ];

        self.call_sqs("DeleteMessage", &params).await?;

        tracing::debug!("Message deleted from SQS");

        Ok(())
    }

    async fn change_visibility(
        &self,
        receipt_handle: &str,
        timeout_seconds: i32,
    ) -> Result<(), DomainError> {
        let timeout_str = timeout_seconds.to_string();
        let params = [
            ("QueueUrl", self.queue_url.as_str()),
            ("ReceiptHandle", receipt_handle),
            ("VisibilityTimeout", timeout_str.as_str()),
        ];

        self.call_sqs("ChangeMessageVisibility", &params).await?;

        tracing::debug!(timeout = timeout_seconds, "Visibility timeout changed");

        Ok(())
    }
}

/// XML実体参照をデコード
fn decode_xml_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&apos;", "'")
}

/// XMLからタグの値を抽出（簡易実装）
fn extract_xml_value(xml: &str, tag: &str) -> Option<String> {
    let start_tag = format!("<{tag}>");
    let end_tag = format!("</{tag}>");

    let start = xml.find(&start_tag)? + start_tag.len();
    let end = xml[start..].find(&end_tag)? + start;

    Some(xml[start..end].to_string())
}

/// SQSメッセージ構造
struct SqsMessage {
    message_id: Option<String>,
    receipt_handle: Option<String>,
    body: Option<String>,
    receive_count: Option<u32>,
}

/// XMLから複数メッセージを抽出（簡易実装）
fn extract_xml_messages(xml: &str) -> Vec<SqsMessage> {
    let mut messages = Vec::new();

    // <Message>タグごとに分割
    let parts: Vec<&str> = xml.split("<Message>").collect();

    for part in parts.iter().skip(1) {
        if let Some(end) = part.find("</Message>") {
            let msg_xml = &part[..end];
            messages.push(SqsMessage {
                message_id: extract_xml_value(msg_xml, "MessageId"),
                receipt_handle: extract_xml_value(msg_xml, "ReceiptHandle"),
                body: extract_xml_value(msg_xml, "Body"),
                receive_count: extract_xml_value(msg_xml, "ApproximateReceiveCount")
                    .and_then(|s| s.parse().ok()),
            });
        }
    }

    messages
}
