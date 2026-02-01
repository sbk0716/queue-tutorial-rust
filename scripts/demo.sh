#!/bin/bash
set -e

# 色の定義
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

API_URL="${API_URL:-http://localhost:8000}"
WORKER_HEALTH_URL="${WORKER_HEALTH_URL:-http://localhost:8001}"

echo -e "${BLUE}========================================${NC}"
echo -e "${BLUE}  Rust Queue Tutorial - 動作確認デモ${NC}"
echo -e "${BLUE}========================================${NC}"
echo ""

# ヘルパー関数
check_command() {
    if ! command -v $1 &> /dev/null; then
        echo -e "${RED}エラー: $1 がインストールされていません${NC}"
        exit 1
    fi
}

success() {
    echo -e "${GREEN}✓ $1${NC}"
}

fail() {
    echo -e "${RED}✗ $1${NC}"
    exit 1
}

info() {
    echo -e "${YELLOW}→ $1${NC}"
}

# 前提条件チェック
echo -e "${BLUE}[前提条件チェック]${NC}"
check_command curl
check_command jq
success "curl, jq がインストール済み"
echo ""

# ========================================
# 1. APIヘルスチェック
# ========================================
echo -e "${BLUE}[1] API ヘルスチェック${NC}"
info "GET $API_URL/health"

HEALTH=$(curl -s "$API_URL/health" || echo '{"error": "connection failed"}')
if echo "$HEALTH" | jq -e '.status == "healthy"' > /dev/null 2>&1; then
    success "API Server is healthy"
    echo "$HEALTH" | jq .
else
    fail "API Server is not responding. cargo run -p api で起動してください"
fi
echo ""

# ========================================
# 2. タスク作成
# ========================================
echo -e "${BLUE}[2] タスク作成${NC}"
info "POST $API_URL/tasks"

TASK=$(curl -s -X POST "$API_URL/tasks" \
    -H "Content-Type: application/json" \
    -d '{"title": "Demo Task", "description": "This is a demo task"}')

TASK_ID=$(echo "$TASK" | jq -r '.id')
if [ "$TASK_ID" != "null" ] && [ -n "$TASK_ID" ]; then
    success "タスク作成成功: $TASK_ID"
    echo "$TASK" | jq .
else
    fail "タスク作成失敗"
fi
echo ""

# ========================================
# 3. タスク一覧取得
# ========================================
echo -e "${BLUE}[3] タスク一覧取得${NC}"
info "GET $API_URL/tasks"

TASKS=$(curl -s "$API_URL/tasks")
TOTAL=$(echo "$TASKS" | jq -r '.total')
success "タスク一覧取得成功: $TOTAL 件"
echo "$TASKS" | jq '.items[:3]'  # 最初の3件のみ表示
echo ""

# ========================================
# 4. 個別タスク取得
# ========================================
echo -e "${BLUE}[4] 個別タスク取得${NC}"
info "GET $API_URL/tasks/$TASK_ID"

SINGLE_TASK=$(curl -s "$API_URL/tasks/$TASK_ID")
if echo "$SINGLE_TASK" | jq -e '.id' > /dev/null 2>&1; then
    success "タスク取得成功"
    echo "$SINGLE_TASK" | jq .
else
    fail "タスク取得失敗"
fi
echo ""

# ========================================
# 5. ステータス更新
# ========================================
echo -e "${BLUE}[5] ステータス更新${NC}"

# 現在のステータスを取得
CURRENT_STATUS=$(curl -s "$API_URL/tasks/$TASK_ID" | jq -r '.status')
info "現在のステータス: $CURRENT_STATUS"

# ステータスに応じて有効な遷移を選択
case "$CURRENT_STATUS" in
    "pending")
        TARGET_STATUS="processing"
        ;;
    "processing")
        TARGET_STATUS="completed"
        ;;
    *)
        echo -e "${YELLOW}⚠ タスクは既に終了状態 ($CURRENT_STATUS) のためスキップ${NC}"
        TARGET_STATUS=""
        ;;
esac

if [ -n "$TARGET_STATUS" ]; then
    info "PUT $API_URL/tasks/$TASK_ID/status → $TARGET_STATUS"
    UPDATED=$(curl -s -X PUT "$API_URL/tasks/$TASK_ID/status" \
        -H "Content-Type: application/json" \
        -d "{\"status\": \"$TARGET_STATUS\"}")

    if echo "$UPDATED" | jq -e ".status == \"$TARGET_STATUS\"" > /dev/null 2>&1; then
        success "ステータス更新成功: $TARGET_STATUS"
        echo "$UPDATED" | jq .
    else
        fail "ステータス更新失敗"
    fi
fi
echo ""

# ========================================
# 6. タスク削除
# ========================================
echo -e "${BLUE}[6] タスク削除${NC}"
info "DELETE $API_URL/tasks/$TASK_ID"

HTTP_CODE=$(curl -s -o /dev/null -w "%{http_code}" -X DELETE "$API_URL/tasks/$TASK_ID")
if [ "$HTTP_CODE" = "204" ]; then
    success "タスク削除成功 (HTTP 204)"
else
    fail "タスク削除失敗 (HTTP $HTTP_CODE)"
fi

# 削除確認
DELETED=$(curl -s -o /dev/null -w "%{http_code}" "$API_URL/tasks/$TASK_ID")
if [ "$DELETED" = "404" ]; then
    success "削除確認: タスクが見つからない (HTTP 404)"
else
    fail "削除確認失敗: タスクがまだ存在します"
fi
echo ""

# ========================================
# 7. Workerヘルスチェック
# ========================================
echo -e "${BLUE}[7] Worker ヘルスチェック${NC}"
info "GET $WORKER_HEALTH_URL/health"

WORKER_HEALTH=$(curl -s "$WORKER_HEALTH_URL/health" 2>/dev/null || echo '{"error": "connection failed"}')
if echo "$WORKER_HEALTH" | jq -e '.status == "healthy"' > /dev/null 2>&1; then
    success "Worker is healthy"
    echo "$WORKER_HEALTH" | jq .
else
    echo -e "${YELLOW}⚠ Worker is not responding. cargo run -p worker で起動してください${NC}"
    WORKER_RUNNING=false
fi
echo ""

# ========================================
# 8. タスク処理フロー確認
# ========================================
echo -e "${BLUE}[8] タスク処理フロー確認${NC}"
info "タスク作成 → Worker処理 → completed確認"

# Workerが起動している場合のみ実行
if [ "$WORKER_RUNNING" != "false" ]; then
    # 新しいタスク作成
    NEW_TASK=$(curl -s -X POST "$API_URL/tasks" \
        -H "Content-Type: application/json" \
        -d '{"title": "Worker Test Task", "description": "Testing Worker processing flow"}')
    NEW_TASK_ID=$(echo "$NEW_TASK" | jq -r '.id')
    success "テストタスク作成: $NEW_TASK_ID"

    # Workerの処理を待つ
    info "Worker処理を待機中... (最大10秒)"
    for i in {1..10}; do
        sleep 1
        STATUS=$(curl -s "$API_URL/tasks/$NEW_TASK_ID" | jq -r '.status')
        echo -n "."
        if [ "$STATUS" = "completed" ]; then
            echo ""
            success "タスク処理完了: status = completed"
            curl -s "$API_URL/tasks/$NEW_TASK_ID" | jq .
            break
        fi
    done
    echo ""

    if [ "$STATUS" != "completed" ]; then
        echo -e "${YELLOW}⚠ タスクがまだ処理されていません (status = $STATUS)${NC}"
        echo -e "${YELLOW}  Workerが正常に動作しているか確認してください${NC}"
    fi

    # クリーンアップ
    curl -s -X DELETE "$API_URL/tasks/$NEW_TASK_ID" > /dev/null
else
    echo -e "${YELLOW}⚠ Workerが起動していないためスキップ${NC}"
fi
echo ""

# ========================================
# 9. ファイルアップロード
# ========================================
echo -e "${BLUE}[9] ファイルアップロード${NC}"
info "POST $API_URL/files (multipart/form-data)"

# テスト用の一時ファイル作成
TEST_FILE=$(mktemp)
echo "Hello, this is a test file for demo!" > "$TEST_FILE"

FILE_UPLOAD=$(curl -s -X POST "$API_URL/files" \
    -F "file=@$TEST_FILE;filename=test-demo.txt;type=text/plain")

FILE_ID=$(echo "$FILE_UPLOAD" | jq -r '.id')
if [ "$FILE_ID" != "null" ] && [ -n "$FILE_ID" ]; then
    success "ファイルアップロード成功: $FILE_ID"
    echo "$FILE_UPLOAD" | jq .
else
    echo -e "${YELLOW}⚠ ファイルアップロード失敗（Storage未設定の可能性）${NC}"
    echo "$FILE_UPLOAD" | jq . 2>/dev/null || echo "$FILE_UPLOAD"
    FILE_ID=""
fi
rm -f "$TEST_FILE"
echo ""

# ========================================
# 10. ファイル一覧取得
# ========================================
echo -e "${BLUE}[10] ファイル一覧取得${NC}"
info "GET $API_URL/files"

FILES=$(curl -s "$API_URL/files")
FILE_COUNT=$(echo "$FILES" | jq 'length')
success "ファイル一覧取得成功: $FILE_COUNT 件"
echo "$FILES" | jq '.[:3]'  # 最初の3件のみ表示
echo ""

# ========================================
# 11. ファイル取得・処理フロー確認
# ========================================
if [ -n "$FILE_ID" ]; then
    echo -e "${BLUE}[11] ファイル取得${NC}"
    info "GET $API_URL/files/$FILE_ID"

    SINGLE_FILE=$(curl -s "$API_URL/files/$FILE_ID")
    if echo "$SINGLE_FILE" | jq -e '.id' > /dev/null 2>&1; then
        success "ファイル取得成功"
        echo "$SINGLE_FILE" | jq .
    else
        echo -e "${YELLOW}⚠ ファイル取得失敗${NC}"
    fi
    echo ""

    # ファイル処理フロー確認
    if [ "$WORKER_RUNNING" != "false" ]; then
        echo -e "${BLUE}[12] ファイル処理フロー確認${NC}"
        info "ファイルアップロード → Worker処理 → processed確認"

        # Workerの処理を待つ
        info "Worker処理を待機中... (最大10秒)"
        for i in {1..10}; do
            sleep 1
            FILE_STATUS=$(curl -s "$API_URL/files/$FILE_ID" | jq -r '.status')
            echo -n "."
            if [ "$FILE_STATUS" = "processed" ]; then
                echo ""
                success "ファイル処理完了: status = processed"
                curl -s "$API_URL/files/$FILE_ID" | jq .
                break
            fi
        done
        echo ""

        if [ "$FILE_STATUS" != "processed" ]; then
            echo -e "${YELLOW}⚠ ファイルがまだ処理されていません (status = $FILE_STATUS)${NC}"
        fi
        echo ""
    fi
else
    echo -e "${YELLOW}⚠ ファイルIDがないためスキップ (ステップ 11, 12)${NC}"
    echo ""
fi

# ========================================
# 13. トランザクション・ロールバック検証
# ========================================
echo -e "${BLUE}[13] トランザクション・ロールバック検証${NC}"

# テスト1: 無効なステータス遷移（completed → processing）
# completed は終了状態なので、どの状態にも遷移できない
info "テスト1: 無効なステータス遷移（completed → processing）"

# タスク作成 → Worker処理完了まで待機
ROLLBACK_TASK=$(curl -s -X POST "$API_URL/tasks" \
    -H "Content-Type: application/json" \
    -d '{"title": "Rollback Test", "description": "Testing transaction rollback"}')
ROLLBACK_TASK_ID=$(echo "$ROLLBACK_TASK" | jq -r '.id')
success "テストタスク作成: $ROLLBACK_TASK_ID"

# Worker処理完了を待機
info "Worker処理完了を待機中..."
for i in {1..10}; do
    sleep 1
    CURRENT_STATUS=$(curl -s "$API_URL/tasks/$ROLLBACK_TASK_ID" | jq -r '.status')
    if [ "$CURRENT_STATUS" = "completed" ]; then
        success "タスク処理完了: status = completed"
        break
    fi
done

if [ "$CURRENT_STATUS" != "completed" ]; then
    echo -e "${YELLOW}⚠ タスクがまだ処理されていません (status = $CURRENT_STATUS)、テストをスキップ${NC}"
else
    # completed → processing（無効）を試行
    info "completed → processing への遷移を試行（無効な遷移）"
    HTTP_CODE=$(curl -s -o /dev/null -w "%{http_code}" -X PUT "$API_URL/tasks/$ROLLBACK_TASK_ID/status" \
        -H "Content-Type: application/json" \
        -d '{"status": "processing"}')

    if [ "$HTTP_CODE" = "422" ]; then
        success "無効な遷移が拒否された (HTTP 422)"
    else
        fail "無効な遷移が許可された (HTTP $HTTP_CODE)"
    fi

    # ロールバック確認：ステータスが completed のままか
    AFTER_STATUS=$(curl -s "$API_URL/tasks/$ROLLBACK_TASK_ID" | jq -r '.status')
    if [ "$AFTER_STATUS" = "completed" ]; then
        success "ロールバック確認: ステータスは completed のまま"
    else
        fail "ロールバック失敗: ステータスが $AFTER_STATUS に変更されている"
    fi
fi

# クリーンアップ
curl -s -X DELETE "$API_URL/tasks/$ROLLBACK_TASK_ID" > /dev/null 2>&1 || true

# テスト2: 存在しないリソースの削除
info "テスト2: 存在しないリソースの削除"
FAKE_UUID="00000000-0000-0000-0000-000000000000"
HTTP_CODE=$(curl -s -o /dev/null -w "%{http_code}" -X DELETE "$API_URL/tasks/$FAKE_UUID")

if [ "$HTTP_CODE" = "404" ]; then
    success "存在しないリソース削除: HTTP 404"
else
    fail "予期しないレスポンス (HTTP $HTTP_CODE)"
fi
echo ""

# ========================================
# 完了
# ========================================
echo -e "${BLUE}========================================${NC}"
echo -e "${GREEN}  動作確認完了！${NC}"
echo -e "${BLUE}========================================${NC}"
