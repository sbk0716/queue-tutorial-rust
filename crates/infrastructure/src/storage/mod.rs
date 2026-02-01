//! ストレージ実装

pub mod aws_s3;
pub mod azure_blob;

pub use aws_s3::S3StorageRepository;
pub use azure_blob::AzureBlobStorageRepository;
