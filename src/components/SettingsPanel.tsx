import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, WatcherStatus } from "../api";
import { ToastItem } from "./Toast";

interface Props {
  onToast: (kind: ToastItem["kind"], text: string) => void;
  onWatcherChange: (w: WatcherStatus) => void;
}

export function SettingsPanel({ onToast, onWatcherChange }: Props) {
  const [watchDir, setWatchDir] = useState("");
  const [storageDir, setStorageDir] = useState("");
  const [deleteSource, setDeleteSource] = useState(false);
  const [autoEndMinutes, setAutoEndMinutes] = useState(0);
  const [registeredUser, setRegisteredUser] = useState("");
  const [loaded, setLoaded] = useState(false);

  useEffect(() => {
    api
      .getSettings()
      .then((s) => {
        setWatchDir(s.watch_dir ?? "");
        setStorageDir(s.storage_dir ?? "");
        setDeleteSource(s.delete_source_after_copy);
        setAutoEndMinutes(s.session_auto_end_minutes);
        setRegisteredUser(s.registered_user ?? "");
        setLoaded(true);
      })
      .catch((e) => onToast("error", String(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const pickFolder = async (setter: (v: string) => void, title: string) => {
    const selected = await open({ directory: true, multiple: false, title });
    if (typeof selected === "string") setter(selected);
  };

  const save = async () => {
    try {
      await api.saveSettings({
        watchDir: watchDir || null,
        storageDir: storageDir || null,
        deleteSourceAfterCopy: deleteSource,
        sessionAutoEndMinutes: autoEndMinutes,
        registeredUser: registeredUser || null,
      });
      onToast("success", "設定を保存しました。");
      onWatcherChange(await api.getWatcherStatus());
    } catch (e) {
      onToast("error", String(e));
    }
  };

  if (!loaded) return <p className="muted">読み込み中...</p>;

  return (
    <section className="settings-panel">
      <h2>設定</h2>

      <div className="setting-group">
        <h3>Nikon受信フォルダ（監視対象）</h3>
        <p className="muted">
          Wireless Transmitter Utility が画像を保存するフォルダを指定してください。
        </p>
        <div className="folder-row">
          <input
            value={watchDir}
            onChange={(e) => setWatchDir(e.target.value)}
            placeholder="例: C:\Users\name\Pictures\NikonTransfer または /Users/name/Pictures/NikonTransfer"
          />
          <button className="btn btn-sm" onClick={() => pickFolder(setWatchDir, "受信フォルダを選択")}>
            参照...
          </button>
        </div>
      </div>

      <div className="setting-group">
        <h3>画像保存先フォルダ（患者フォルダのルート）</h3>
        <p className="muted">
          この配下に「年/月/日/患者ID」のフォルダが自動作成されます。
        </p>
        <div className="folder-row">
          <input
            value={storageDir}
            onChange={(e) => setStorageDir(e.target.value)}
            placeholder="例: D:\DentalPhotos または /Users/Shared/DentalPhotos"
          />
          <button className="btn btn-sm" onClick={() => pickFolder(setStorageDir, "保存先フォルダを選択")}>
            参照...
          </button>
        </div>
      </div>

      <div className="setting-group">
        <h3>コピー後の受信フォルダ側ファイル</h3>
        <label className="checkbox-row">
          <input
            type="checkbox"
            checked={deleteSource}
            onChange={(e) => setDeleteSource(e.target.checked)}
          />
          コピー完了・ハッシュ照合後に受信フォルダ側のファイルを削除する
        </label>
        <p className="muted">
          初期設定ではコピーのみ行い、受信フォルダのファイルは残します。
        </p>
      </div>

      <div className="setting-group">
        <h3>撮影セッションの自動終了</h3>
        <label className="inline-row">
          無操作
          <input
            type="number"
            min={0}
            max={480}
            value={autoEndMinutes}
            onChange={(e) => setAutoEndMinutes(Number(e.target.value))}
            className="num-input"
          />
          分でセッションを自動終了（0 = 無効）
        </label>
      </div>

      <div className="setting-group">
        <h3>登録ユーザー名</h3>
        <input
          value={registeredUser}
          onChange={(e) => setRegisteredUser(e.target.value)}
          placeholder="例: 受付A"
        />
      </div>

      <button className="btn btn-primary" onClick={save}>
        設定を保存
      </button>
    </section>
  );
}
