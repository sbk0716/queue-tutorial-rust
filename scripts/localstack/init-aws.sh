#!/bin/bash
# LocalStack起動時に自動実行される初期化スクリプト
# /etc/localstack/init/ready.d/ にマウントして使用

set -e

echo "Initializing AWS resources (region: $AWS_DEFAULT_REGION)..."

# SQSキュー作成
echo "Creating SQS queues..."
awslocal sqs create-queue --queue-name task-queue
awslocal sqs create-queue --queue-name task-queue-dlq
awslocal sqs create-queue --queue-name file-queue
awslocal sqs create-queue --queue-name file-queue-dlq

# S3バケット作成
echo "Creating S3 bucket..."
awslocal s3 mb s3://uploads

echo ""
echo "AWS resources initialized!"
awslocal sqs list-queues
awslocal s3 ls
