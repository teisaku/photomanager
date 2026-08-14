# ビルドマニュアル

本書は、ソースコードから macOS用（.dmg）／Windows用（.msi / .exe）のインストーラーを作成する手順を説明します。**方法A（GitHub Actions）が最も簡単で、MacやWindowsの実機に開発環境を用意する必要がありません。**

## 方法A: GitHub Actions で自動ビルド（推奨）

### 手順

1. GitHubに新しいリポジトリを作成します（Privateで構いません）。
2. 本プロジェクト一式をpushします。

   ```bash
   cd dental-photo-manager
   git init
   git add .
   git commit -m "initial commit"
   git remote add origin https://github.com/<あなたのアカウント>/<リポジトリ名>.git
   git push -u origin main
   ```

3. GitHubのリポジトリページで **「Actions」タブ → 「Build Desktop App」→ 「Run workflow」** をクリックします（`v0.1.0` のようなタグをpushしても自動実行されます）。
4. 15〜25分ほどでビルドが完了します。実行結果ページ下部の **「Artifacts」** から以下をダウンロードできます。

   | Artifact名 | 内容 |
   |------------|------|
   | `DentalPhotoManager-macos-apple-silicon` | M1/M2/M3 Mac用 `.dmg` / `.app` |
   | `DentalPhotoManager-macos-intel` | Intel Mac用 `.dmg` / `.app` |
   | `DentalPhotoManager-windows-x64` | Windows 11用 `.msi` / セットアップ`.exe` |

### コード署名について（任意）

署名なしでもインストール・実行は可能ですが、初回起動時にOSの警告が表示されます（回避手順は setup-manual.md 参照）。警告を出さないためには、Apple Developer証明書（macOS）やコード署名証明書（Windows）を取得し、Tauriの署名設定を `tauri.conf.json` と GitHub Secrets に追加してください（[Tauri公式ドキュメント](https://tauri.app/distribute/)参照）。

## 方法B: 実機でローカルビルド

### macOS でのビルド

```bash
# 前提ツールの導入
xcode-select --install                    # Xcode Command Line Tools
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust
brew install node pnpm                    # Node.js 22+ / pnpm

# ビルド
cd dental-photo-manager
pnpm install
pnpm tauri build
# 生成物: src-tauri/target/release/bundle/dmg/*.dmg
#         src-tauri/target/release/bundle/macos/*.app
```

Apple Silicon のMacで Intel用も作る場合は `rustup target add x86_64-apple-darwin` の後、`pnpm tauri build --target x86_64-apple-darwin` を実行します。

### Windows 11 でのビルド

1. [Visual Studio Build Tools](https://visualstudio.microsoft.com/ja/visual-cpp-build-tools/) をインストールし、「C++によるデスクトップ開発」ワークロードを選択します。
2. [Rust（rustup）](https://rustup.rs/) をインストールします（MSVCツールチェーン）。
3. [Node.js 22+](https://nodejs.org/) をインストールし、`npm install -g pnpm` を実行します。
4. ビルドします。

   ```powershell
   cd dental-photo-manager
   pnpm install
   pnpm tauri build
   # 生成物: src-tauri\target\release\bundle\msi\*.msi
   #         src-tauri\target\release\bundle\nsis\*-setup.exe
   ```

## 開発モードでの起動

コードを修正しながら動作確認する場合は、インストーラーを作らずに次のコマンドで起動できます（ホットリロード対応）。

```bash
pnpm tauri dev
```

## テストの実行

バックエンド（フォルダ監視ルール・取り込みパイプライン・DB層）の自動テストは次で実行します。

```bash
cd src-tauri
cargo test
```

11件のテストがすべて `ok` になることを確認してください。テスト内容の詳細は [test-specification.md](test-specification.md) を参照してください。

## よくあるビルドエラー

| 症状 | 対処 |
|------|------|
| `error: linker 'link.exe' not found`（Windows） | Visual Studio Build Tools のC++ワークロードが未導入。導入後にターミナルを再起動 |
| `xcrun: error`（macOS） | `xcode-select --install` を実行 |
| `pnpm: command not found` | `npm install -g pnpm` を実行 |
| GitHub Actionsで依存解決に失敗 | `pnpm-lock.yaml` がコミットされているか確認 |
