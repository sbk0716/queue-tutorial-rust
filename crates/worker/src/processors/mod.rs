//! プロセッサレジストリ

pub mod file_processor;
pub mod task_processor;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;

use domain::entities::{MessageType, QueueMessage};

pub use file_processor::FileProcessor;
pub use task_processor::TaskProcessor;

/// メッセージプロセッサトレイト
#[async_trait]
pub trait MessageProcessor: Send + Sync {
    /// メッセージを処理する
    async fn process(&self, message: &QueueMessage) -> anyhow::Result<()>;
}

/// プロセッサレジストリ
pub struct ProcessorRegistry {
    processors: HashMap<MessageType, Arc<dyn MessageProcessor>>,
}

impl ProcessorRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self {
            processors: HashMap::new(),
        }
    }

    /// プロセッサを登録する
    pub fn register(&mut self, message_type: MessageType, processor: Arc<dyn MessageProcessor>) {
        self.processors.insert(message_type, processor);
    }

    /// メッセージを処理する
    pub async fn process(&self, message: &QueueMessage) -> anyhow::Result<()> {
        let processor = self.processors.get(&message.message_type).ok_or_else(|| {
            anyhow::anyhow!("No processor registered for {:?}", message.message_type)
        })?;

        processor.process(message).await
    }
}

impl Default for ProcessorRegistry {
    fn default() -> Self {
        Self::new()
    }
}
