# Zenn本 カバー画像

このディレクトリには、Zenn本「Rust + Axum で学ぶ 実践キューイングシステム入門」のカバー画像が含まれています。

---

## ファイル一覧

- **cover.png** - 完成したカバー画像（500×700px）
- **cover.html** - カバー画像のソース（HTML/CSS）

---

## カバー画像について

### 仕様

- **サイズ**: 500px × 700px（Zenn推奨比率 1:1.4）
- **形式**: PNG
- **作成者**: shibatoki

### デザインコンセプト

- **Rustオレンジ**: Rust公式カラー（#de7740）をベースにしたグラデーション
- **ミニマリスト**: シンプルで洗練されたデザイン
- **プロフェッショナル**: エンタープライズ向け技術書らしい雰囲気

### デザイン要素

- Rustオレンジグラデーション背景（#de7740 → #b7410e）
- クリーンなタイポグラフィ
- サブタイトル（AWS / Azure 対応の非同期処理システム）
- 技術スタック表示（Rust, Axum, Tokio, sqlx）
- 作成年（2026）

---

## Zennへのアップロード

### 手順

1. cover.htmlをブラウザで開く
2. スクリーンショットを撮影してcover.pngとして保存
3. Zennのダッシュボードにアクセス
4. 本の編集ページで「カバー画像」セクションにアップロード

### 注意事項

- ファイルサイズ: 1MB以下推奨
- 形式: PNG, JPEG対応
- 比率: 1:1.4を推奨（500×700px）

---

## カスタマイズ方法

### 1. cover.htmlを編集

```html
<!-- タイトルを変更 -->
<h1 class="main-title">
    実践<br>
    <span class="highlight">キューイング</span><br>
    システム入門
</h1>

<!-- サブタイトルを変更 -->
<div class="subtitle">新しいサブタイトル</div>
```

### 2. 色を変更

```css
/* Rustカラー（オレンジ） */
.main-title .highlight {
    background: linear-gradient(90deg, #de7740, #b7410e);
}

/* バッジ */
.tech-badge {
    background: rgba(222, 119, 64, 0.08);
    border: 1px solid rgba(222, 119, 64, 0.25);
    color: #de7740;
}
```

### 3. 再生成

```bash
# cover.htmlをブラウザで開く
open cover.html

# スクリーンショットを撮影して保存
# → cover.png として保存
```

### スクリーンショット撮影（macOS）

```bash
# Chromeでcover.htmlを開き、DevToolsでスクリーンショットを撮影
# 1. Chrome DevTools を開く (Cmd + Option + I)
# 2. Cmd + Shift + P で "Capture node screenshot" を選択
# 3. .cover 要素を選択してスクリーンショット
```

---

## 技術スタック

本書で扱う技術:

| 分類 | 技術 |
|------|------|
| 言語 | Rust 1.85 |
| Web Framework | Axum 0.8 |
| Async Runtime | Tokio |
| Database | PostgreSQL (sqlx) |
| Queue | AWS SQS / Azure Queue Storage |
| Storage | AWS S3 / Azure Blob Storage |
| Local Dev | LocalStack, Azurite, Docker Compose |
