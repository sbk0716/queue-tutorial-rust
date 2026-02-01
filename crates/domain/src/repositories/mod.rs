//! リポジトリトレイト定義
//!
//! キュー・ストレージのトレイト（インターフェース）を定義
//! 実装は infrastructure クレートに配置
//!
//! Task/File のDB操作は infrastructure::database::repositories に移動

pub mod queue_repository;
pub mod storage_repository;

// Queue操作（トレイトベース - AWS/Azure実装切り替えのため）
pub use queue_repository::QueueRepository;

// Storage操作（トレイトベース - AWS/Azure実装切り替えのため）
pub use storage_repository::StorageRepository;
