//! キュー実装

pub mod aws_sqs;
pub mod azure_queue;

pub use aws_sqs::SqsQueueRepository;
pub use azure_queue::AzureQueueRepository;
