-- タスクテーブル
CREATE TABLE IF NOT EXISTS app.tasks (
    id UUID PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    description TEXT,
    status VARCHAR(50) NOT NULL DEFAULT 'pending',
    retry_count INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- インデックス
CREATE INDEX IF NOT EXISTS idx_tasks_status ON app.tasks(status);
CREATE INDEX IF NOT EXISTS idx_tasks_created_at ON app.tasks(created_at DESC);

-- 更新日時自動更新トリガー関数（appスキーマに作成）
CREATE OR REPLACE FUNCTION app.update_updated_at_column()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = NOW();
    RETURN NEW;
END;
$$ language 'plpgsql';

DROP TRIGGER IF EXISTS update_tasks_updated_at ON app.tasks;
CREATE TRIGGER update_tasks_updated_at
    BEFORE UPDATE ON app.tasks
    FOR EACH ROW
    EXECUTE FUNCTION app.update_updated_at_column();
