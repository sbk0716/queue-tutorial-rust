//! キューポーリング（指数バックオフ）

use std::sync::Arc;
use std::time::Duration;

use rand::Rng;

use domain::entities::QueueMessage;
use domain::repositories::QueueRepository;
use shared::config::WorkerConfig;

use crate::processors::ProcessorRegistry;

/// 指数バックオフ
pub struct ExponentialBackoff {
    base_delay_ms: u64,
    max_delay_ms: u64,
    current_delay_ms: u64,
}

impl ExponentialBackoff {
    #[must_use]
    pub fn new(base_delay_ms: u64, max_delay_ms: u64) -> Self {
        Self {
            base_delay_ms,
            max_delay_ms,
            current_delay_ms: base_delay_ms,
        }
    }

    /// 次の待機時間を取得し、遅延を増加させる
    pub fn next_delay(&mut self) -> Duration {
        let delay = self.current_delay_ms;

        // ジッター追加（±25%）
        let jitter = rand::rng().random_range(0.75..1.25);
        let jittered_delay = (delay as f64 * jitter) as u64;

        // 次回の遅延を倍増（上限まで）
        self.current_delay_ms = (self.current_delay_ms * 2).min(self.max_delay_ms);

        Duration::from_millis(jittered_delay)
    }

    /// バックオフをリセット
    pub fn reset(&mut self) {
        self.current_delay_ms = self.base_delay_ms;
    }
}

/// キューポーラー
pub struct QueuePoller {
    queue: Arc<dyn QueueRepository>,
    processor_registry: ProcessorRegistry,
    config: WorkerConfig,
}

impl QueuePoller {
    pub fn new(
        queue: Arc<dyn QueueRepository>,
        processor_registry: ProcessorRegistry,
        config: WorkerConfig,
    ) -> Self {
        Self {
            queue,
            processor_registry,
            config,
        }
    }

    /// ポーリングを開始する
    pub async fn run(&self) -> anyhow::Result<()> {
        let mut backoff =
            ExponentialBackoff::new(self.config.base_delay_ms, self.config.max_delay_ms);

        tracing::info!(
            batch_size = self.config.batch_size,
            max_retries = self.config.max_retries,
            "Starting queue polling"
        );

        loop {
            match self.queue.receive(self.config.batch_size).await {
                Ok(messages) if messages.is_empty() => {
                    // メッセージなし → バックオフ増加
                    let delay = backoff.next_delay();
                    tracing::debug!(delay_ms = delay.as_millis(), "No messages, backing off");
                    tokio::time::sleep(delay).await;
                }
                Ok(messages) => {
                    // メッセージあり → バックオフリセット
                    backoff.reset();
                    tracing::debug!(count = messages.len(), "Received messages");

                    for message in messages {
                        if let Err(e) = self.process_message(message).await {
                            tracing::error!(error = %e, "Failed to process message");
                        }
                    }
                }
                Err(e) => {
                    tracing::error!(error = %e, "Failed to receive messages");
                    let delay = backoff.next_delay();
                    tokio::time::sleep(delay).await;
                }
            }
        }
    }

    /// メッセージを処理する
    async fn process_message(&self, message: QueueMessage) -> anyhow::Result<()> {
        let message_id = message.message_id.clone().unwrap_or_default();
        let receipt_handle = message.receipt_handle.clone();

        tracing::info!(
            message_id = %message_id,
            message_type = ?message.message_type,
            receive_count = message.receive_count,
            "Processing message"
        );

        // 最大リトライ回数チェック
        if message.receive_count > self.config.max_retries {
            tracing::warn!(
                message_id = %message_id,
                receive_count = message.receive_count,
                "Message exceeded max retries, will be moved to DLQ"
            );
            // DLQに移動（SQSの場合は削除しなければ自動的にDLQへ）
            if let Some(handle) = &receipt_handle {
                self.queue.delete(handle).await?;
            }
            return Ok(());
        }

        // プロセッサで処理
        match self.processor_registry.process(&message).await {
            Ok(()) => {
                // 成功 → メッセージ削除
                if let Some(handle) = &receipt_handle {
                    self.queue.delete(handle).await?;
                }
                tracing::info!(message_id = %message_id, "Message processed successfully");
            }
            Err(e) => {
                // 失敗 → ログ出力（削除しないことでリトライ）
                tracing::error!(
                    message_id = %message_id,
                    error = %e,
                    "Message processing failed, will retry"
                );
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_exponential_backoff() {
        let mut backoff = ExponentialBackoff::new(100, 10000);

        // 初回は100ms前後
        let d1 = backoff.next_delay();
        assert!(d1.as_millis() >= 75 && d1.as_millis() <= 125);

        // 2回目は200ms前後
        let d2 = backoff.next_delay();
        assert!(d2.as_millis() >= 150 && d2.as_millis() <= 250);

        // リセット後は100ms前後
        backoff.reset();
        let d3 = backoff.next_delay();
        assert!(d3.as_millis() >= 75 && d3.as_millis() <= 125);
    }
}
