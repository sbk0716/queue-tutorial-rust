# API仕様

ベースURL: `http://localhost:8000`

## ヘルスチェック

### GET /health

```bash
curl http://localhost:8000/health
```

レスポンス:
```json
{
  "status": "healthy",
  "version": "0.1.0"
}
```

## タスクAPI

### POST /tasks - タスク作成

```bash
curl -X POST http://localhost:8000/tasks \
  -H "Content-Type: application/json" \
  -d '{"title": "Sample Task", "description": "This is a sample task"}'
```

レスポンス (201 Created):
```json
{
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "title": "Sample Task",
  "description": "This is a sample task",
  "status": "pending",
  "retry_count": 0,
  "created_at": "2026-01-31T12:00:00Z",
  "updated_at": "2026-01-31T12:00:00Z"
}
```

### GET /tasks - タスク一覧

```bash
curl http://localhost:8000/tasks
```

クエリパラメータ:
| パラメータ | 型 | デフォルト | 説明 |
|-----------|-----|----------|------|
| limit | int | 20 | 取得件数 |
| offset | int | 0 | オフセット |

レスポンス:
```json
{
  "items": [...],
  "total": 100,
  "limit": 20,
  "offset": 0
}
```

### GET /tasks/{id} - タスク取得

```bash
curl http://localhost:8000/tasks/550e8400-e29b-41d4-a716-446655440000
```

レスポンス:
```json
{
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "title": "Sample Task",
  "description": "This is a sample task",
  "status": "completed",
  "retry_count": 0,
  "created_at": "2026-01-31T12:00:00Z",
  "updated_at": "2026-01-31T12:01:00Z"
}
```

### PUT /tasks/{id}/status - ステータス更新

```bash
curl -X PUT http://localhost:8000/tasks/550e8400-e29b-41d4-a716-446655440000/status \
  -H "Content-Type: application/json" \
  -d '{"status": "completed"}'
```

有効なステータス遷移:
- `pending` → `processing`
- `processing` → `completed` / `failed`

レスポンス:
```json
{
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "status": "completed",
  ...
}
```

### DELETE /tasks/{id} - タスク削除

```bash
curl -X DELETE http://localhost:8000/tasks/550e8400-e29b-41d4-a716-446655440000
```

レスポンス:
- 204 No Content - 削除成功
- 404 Not Found - タスクが存在しない

## ファイルAPI

### POST /files - ファイルアップロード

```bash
curl -X POST http://localhost:8000/files \
  -F "file=@/path/to/file.txt;type=text/plain"
```

レスポンス (201 Created):
```json
{
  "id": "660e8400-e29b-41d4-a716-446655440001",
  "original_name": "file.txt",
  "storage_key": "uploads/2026/01/xxx/file.txt",
  "content_type": "text/plain",
  "size_bytes": 1234,
  "status": "uploaded",
  "error_message": null,
  "created_at": "2026-01-31T12:00:00Z",
  "updated_at": "2026-01-31T12:00:00Z"
}
```

### GET /files - ファイル一覧

```bash
curl http://localhost:8000/files
```

レスポンス:
```json
[
  {
    "id": "660e8400-e29b-41d4-a716-446655440001",
    "original_name": "file.txt",
    "storage_key": "uploads/2026/01/xxx/file.txt",
    "content_type": "text/plain",
    "size_bytes": 1234,
    "status": "processed",
    "error_message": null,
    "created_at": "2026-01-31T12:00:00Z",
    "updated_at": "2026-01-31T12:01:00Z"
  }
]
```

### GET /files/{id} - ファイル取得

```bash
curl http://localhost:8000/files/660e8400-e29b-41d4-a716-446655440001
```

レスポンス:
```json
{
  "id": "660e8400-e29b-41d4-a716-446655440001",
  "original_name": "file.txt",
  "storage_key": "uploads/2026/01/xxx/file.txt",
  "content_type": "text/plain",
  "size_bytes": 1234,
  "status": "processed",
  "error_message": null,
  "created_at": "2026-01-31T12:00:00Z",
  "updated_at": "2026-01-31T12:01:00Z"
}
```

## ステータス一覧

### タスクステータス

| ステータス | 説明 |
|-----------|------|
| pending | 作成直後、未処理 |
| processing | Worker処理中 |
| completed | 処理完了 |
| failed | 処理失敗 |

### ファイルステータス

| ステータス | 説明 |
|-----------|------|
| uploaded | アップロード完了、未処理 |
| processing | Worker処理中 |
| processed | 処理完了 |
| failed | 処理失敗 |

## エラーレスポンス

```json
{
  "error": "Not Found",
  "message": "Task not found: 550e8400-e29b-41d4-a716-446655440000"
}
```

| HTTPステータス | 説明 |
|---------------|------|
| 400 | Bad Request - リクエスト不正 |
| 404 | Not Found - リソースが見つからない |
| 422 | Unprocessable Entity - バリデーションエラー |
| 500 | Internal Server Error - サーバーエラー |
