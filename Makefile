.PHONY: up up-azure down build restart logs migrate migrate-add test clean \
        demo dev-build release-build fmt lint sqlx-prepare run-api run-worker

# ============================================
# Docker Compose
# ============================================

# 起動（LocalStack使用）
up:
	docker compose up -d

# 起動（Azurite使用）
up-azure:
	docker compose --profile azure up -d

# 停止
down:
	docker compose down

# ビルド＆起動
build:
	docker compose build
	docker compose up -d

# 再起動
restart:
	docker compose restart

# 全ログ
logs:
	docker compose logs -f

# ============================================
# Database
# ============================================

# マイグレーション実行
migrate:
	sqlx migrate run --database-url postgres://tutorial:tutorial@localhost:5432/queue_tutorial

# マイグレーション作成
migrate-add:
	@read -p "Migration name: " name; \
	sqlx migrate add $$name

# ============================================
# Demo
# ============================================

# デモスクリプト実行
demo:
	./scripts/demo.sh

# ============================================
# Development
# ============================================

# ローカルビルド
dev-build:
	cargo build

# リリースビルド
release-build:
	cargo build --release

# ローカルテスト
test:
	cargo test --all

# フォーマット
fmt:
	cargo fmt

# Lint
lint:
	cargo clippy -- -D warnings

# sqlxオフラインモード準備
sqlx-prepare:
	cargo sqlx prepare

# API実行（LocalStack）
run-api:
	cargo run -p api

# API実行（Azurite）
run-api-azure:
	CONFIG_PATH=config/local-azure.yaml cargo run -p api

# Worker実行（LocalStack）
run-worker:
	cargo run -p worker

# Worker実行（Azurite）
run-worker-azure:
	CONFIG_PATH=config/local-azure.yaml cargo run -p worker

# ============================================
# Cleanup
# ============================================

clean:
	docker compose down -v
	cargo clean
