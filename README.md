# 歯科画像管理システム（Dental Photo Manager）

Nikon Z50 などのカメラから **Wireless Transmitter Utility（WTU）** 経由でPCに転送された口腔内写真を、**受付中の患者に自動的に紐付けて整理・保存** するデスクトップアプリケーションです。macOS と Windows 11 の両方で動作します。

本リポジトリは **第1段階（最小実用版）** の実装です。第2段階以降の構想（NAS同期、ユーザーログイン、暗号化、レセコン連携など）は実装対象外ですが、拡張を想定したデータ構造になっています。

## 主な機能（第1段階）

| 機能 | 内容 |
|------|------|
| 患者管理 | 患者ID・氏名・フリガナ・生年月日・メモの登録、部分一致検索（ID／氏名／フリガナ） |
| 撮影セッション | 患者を選んで「撮影開始」→ 以降に受信した画像がその患者に自動紐付け。患者切り替え時は確認ダイアログで取り違えを防止。無操作時間による自動終了（設定可） |
| フォルダ監視 | WTUの保存先フォルダをリアルタイム監視（FSEvents / ReadDirectoryChangesW）＋15秒周期の補完スキャン。書き込み途中のファイルはサイズ安定を確認してから処理 |
| 画像自動登録 | コピー → SHA-256ハッシュ照合 → SQLite登録 → （オプションで）受信側ファイル削除。二重登録はパスとファイル内容の両方で防止 |
| 保存フォルダ構成 | `保存先ルート/YYYY/MM/DD/患者ID/患者ID_YYYYMMDD_HHMMSS_連番.拡張子`（個人名はファイル名に使用しません） |
| 対応画像形式 | JPEG / JPG / HEIF（HEIC） / TIFF / NEF（RAW） |
| UI | 現在の撮影対象患者・受信枚数・監視状態を常時ヘッダー表示。受信画像のサムネイルを即時表示（JPEG。NEF等は形式バッジ表示） |

## 画面イメージ

| 撮影セッション中 | 画像の自動取り込み |
|---|---|
| ![session](docs/screenshots/ui_session.png) | ![ingest](docs/screenshots/ui_nef.png) |

## 技術構成

| レイヤー | 技術 |
|----------|------|
| フレームワーク | [Tauri 2](https://tauri.app/)（軽量・高速、ネイティブ配布可能） |
| フロントエンド | React 19 + TypeScript + Vite |
| バックエンド | Rust（`notify` によるフォルダ監視、`rusqlite` bundled、`sha2` ハッシュ照合） |
| データベース | SQLite（画像本体は保存せず、ファイルパスとメタ情報のみ管理） |

## ディレクトリ構成

```
dental-photo-manager/
├── src/                      # フロントエンド（React + TypeScript）
│   ├── App.tsx               # 画面全体・タブ・イベント購読
│   ├── api.ts                # Rustコマンドの型付きラッパー
│   └── components/
│       ├── SessionHeader.tsx # 常時表示ヘッダー（患者・受信枚数・監視状態）
│       ├── PatientPanel.tsx  # 患者登録・検索・セッション開始（切替確認）
│       ├── ImageGrid.tsx     # 受信画像サムネイル一覧
│       ├── SettingsPanel.tsx # フォルダ・削除オプション・自動終了設定
│       └── Toast.tsx         # 通知表示
├── src-tauri/                # バックエンド（Rust）
│   ├── src/
│   │   ├── lib.rs            # アプリ配線・状態管理・自動終了タイマー
│   │   ├── db.rs             # SQLiteスキーマ・患者/セッション/画像操作
│   │   ├── watcher.rs        # フォルダ監視（イベント＋周期スキャン、安定判定）
│   │   ├── ingest.rs         # コピー→ハッシュ照合→登録パイプライン
│   │   ├── session.rs        # 撮影セッション状態
│   │   └── commands.rs       # フロントエンドに公開するコマンド
│   ├── tests/                # 単体・統合テスト（11件）
│   └── tauri.conf.json
├── .github/workflows/build.yml  # macOS / Windows インストーラー自動ビルド
└── docs/
    ├── setup-manual.md       # 導入・初期設定手順（WTU連携含む）
    ├── build-manual.md       # ビルド手順（GitHub Actions / ローカル）
    └── test-specification.md # テスト仕様・実機確認チェックリスト
```

## クイックスタート（開発者向け）

前提: Node.js 22+ / pnpm / Rust（stable）/ 各OSのTauri前提パッケージ（詳細は [docs/build-manual.md](docs/build-manual.md)）。

```bash
pnpm install          # 依存関係のインストール
pnpm tauri dev        # 開発モードで起動
pnpm tauri build      # 配布用インストーラーのビルド
cargo test            # バックエンドのテスト実行（src-tauri内で）
```

## インストーラーの入手

GitHubにpushして Actions の「Build Desktop App」を実行すると、macOS（Apple Silicon / Intel）用 `.dmg` と Windows用 `.msi` / `.exe` が自動生成されます。手順の詳細は [docs/build-manual.md](docs/build-manual.md) を参照してください。

## データの保存場所

| 項目 | 場所 |
|------|------|
| データベース | macOS: `~/Library/Application Support/jp.dental.photo-manager/dental_photos.sqlite3`<br>Windows: `%APPDATA%\jp.dental.photo-manager\dental_photos.sqlite3` |
| 画像ファイル | 設定画面で指定した保存先フォルダ（`YYYY/MM/DD/患者ID/` 配下） |

## 第2段階以降（本バージョン未実装）

NASへの同期・バックアップ、ユーザーログインと操作ログ、保存データの暗号化、画像の閲覧・比較ビューア、レセコン連携などは第2段階以降の拡張として設計上考慮していますが、本バージョンには含まれません。

## ライセンス

院内利用を想定した受託開発コードです。再配布ポリシーは発注元の指示に従ってください。
