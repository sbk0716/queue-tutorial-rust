#!/bin/bash
# Azurite起動時に自動実行される初期化スクリプト
# azurite-initコンテナから実行

set -e

echo "Waiting for Azurite to be ready..."
sleep 3

echo "Initializing Azure resources..."

# Azurite接続文字列（コンテナ内からはazuriteホスト名を使用）
export AZURE_STORAGE_CONNECTION_STRING="DefaultEndpointsProtocol=http;AccountName=devstoreaccount1;AccountKey=Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==;BlobEndpoint=http://azurite:10000/devstoreaccount1;QueueEndpoint=http://azurite:10001/devstoreaccount1;"

# キュー作成
echo "Creating queues..."
az storage queue create -n task-queue --only-show-errors 2>/dev/null || true
az storage queue create -n task-queue-dlq --only-show-errors 2>/dev/null || true
az storage queue create -n file-queue --only-show-errors 2>/dev/null || true
az storage queue create -n file-queue-dlq --only-show-errors 2>/dev/null || true

# Blobコンテナ作成
echo "Creating blob container..."
az storage container create -n uploads --only-show-errors 2>/dev/null || true

echo ""
echo "Azure resources initialized!"
echo ""
echo "Queues:"
az storage queue list --only-show-errors 2>/dev/null | grep '"name"' || echo "  (none listed)"
echo ""
echo "Containers:"
az storage container list --only-show-errors 2>/dev/null | grep '"name"' || echo "  (none listed)"
