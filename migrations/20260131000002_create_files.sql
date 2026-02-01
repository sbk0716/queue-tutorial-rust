-- ファイルテーブル
CREATE TABLE IF NOT EXISTS app.files (
    id UUID PRIMARY KEY,
    original_name VARCHAR(255) NOT NULL,
    storage_key VARCHAR(512) NOT NULL,
    content_type VARCHAR(255) NOT NULL,
    size_bytes BIGINT NOT NULL,
    status VARCHAR(50) NOT NULL DEFAULT 'uploading',
    error_message TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- インデックス
CREATE INDEX IF NOT EXISTS idx_files_status ON app.files(status);
CREATE INDEX IF NOT EXISTS idx_files_created_at ON app.files(created_at DESC);

-- 更新日時自動更新トリガー
DROP TRIGGER IF EXISTS update_files_updated_at ON app.files;
CREATE TRIGGER update_files_updated_at
    BEFORE UPDATE ON app.files
    FOR EACH ROW
    EXECUTE FUNCTION app.update_updated_at_column();
