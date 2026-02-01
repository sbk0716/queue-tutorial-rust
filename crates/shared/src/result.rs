//! Result型エイリアス

use crate::error::AppError;

/// アプリケーション共通のResult型
pub type AppResult<T> = Result<T, AppError>;
