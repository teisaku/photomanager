import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, IngestEvent, SessionInfo, WatcherStatus } from "./api";
import { SessionHeader } from "./components/SessionHeader";
import { PatientPanel } from "./components/PatientPanel";
import { ImageGrid } from "./components/ImageGrid";
import { SettingsPanel } from "./components/SettingsPanel";
import { Toast, ToastItem } from "./components/Toast";
import "./App.css";

type Tab = "capture" | "patients" | "settings";

export default function App() {
  const [tab, setTab] = useState<Tab>("capture");
  const [session, setSession] = useState<SessionInfo>({
    active: false,
    session_uuid: null,
    patient_id: null,
    patient_name: null,
    started_at: null,
    image_count: 0,
  });
  const [watcher, setWatcher] = useState<WatcherStatus>({ active: false, watch_dir: null });
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [refreshKey, setRefreshKey] = useState(0);

  const pushToast = useCallback((kind: ToastItem["kind"], text: string) => {
    const id = Date.now() + Math.random();
    setToasts((prev) => [...prev, { id, kind, text }]);
    setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 5000);
  }, []);

  const refreshStatus = useCallback(async () => {
    try {
      const [s, w] = await Promise.all([api.getSessionInfo(), api.getWatcherStatus()]);
      setSession(s);
      setWatcher(w);
    } catch (e) {
      console.error(e);
    }
  }, []);

  useEffect(() => {
    refreshStatus();

    const unlisteners: Promise<() => void>[] = [];

    unlisteners.push(
      listen<IngestEvent>("image-ingested", (ev) => {
        const p = ev.payload;
        if (p.status === "registered") {
          pushToast("success", `画像を登録しました（${p.session_image_count}枚目）`);
          setSession((prev) => ({ ...prev, image_count: p.session_image_count }));
          setRefreshKey((k) => k + 1);
        } else if (p.status === "duplicate") {
          pushToast("info", `重複のためスキップ: ${p.message ?? ""}`);
        } else if (p.status === "no_session") {
          pushToast("warn", "画像を受信しましたが、撮影セッションが開始されていません。");
        } else {
          pushToast("error", `登録エラー: ${p.message ?? "不明なエラー"}`);
        }
      })
    );

    unlisteners.push(
      listen<SessionInfo>("session-changed", (ev) => {
        setSession(ev.payload);
        setRefreshKey((k) => k + 1);
      })
    );

    unlisteners.push(
      listen<string>("session-auto-ended", () => {
        pushToast("info", "一定時間操作がなかったため、撮影セッションを自動終了しました。");
      })
    );

    unlisteners.push(
      listen<WatcherStatus>("watcher-status", (ev) => setWatcher(ev.payload))
    );

    return () => {
      unlisteners.forEach((u) => u.then((fn) => fn()));
    };
  }, [pushToast, refreshStatus]);

  return (
    <div className="app">
      <SessionHeader
        session={session}
        watcher={watcher}
        onEndSession={async () => {
          if (!window.confirm("撮影セッションを終了しますか？")) return;
          try {
            setSession(await api.endSession());
            pushToast("info", "撮影セッションを終了しました。");
          } catch (e) {
            pushToast("error", String(e));
          }
        }}
        onToggleWatch={async () => {
          try {
            setWatcher(watcher.active ? await api.stopWatching() : await api.startWatching());
          } catch (e) {
            pushToast("error", String(e));
          }
        }}
      />

      <nav className="tabs">
        <button className={tab === "capture" ? "active" : ""} onClick={() => setTab("capture")}>
          撮影
        </button>
        <button className={tab === "patients" ? "active" : ""} onClick={() => setTab("patients")}>
          患者管理
        </button>
        <button className={tab === "settings" ? "active" : ""} onClick={() => setTab("settings")}>
          設定
        </button>
      </nav>

      <main className="content">
        {tab === "capture" && (
          <div className="capture-layout">
            <PatientPanel
              mode="capture"
              session={session}
              onSessionChange={(s) => {
                setSession(s);
                setRefreshKey((k) => k + 1);
              }}
              onToast={pushToast}
            />
            <ImageGrid
              key={refreshKey}
              sessionUuid={session.session_uuid ?? undefined}
              patientId={session.patient_id ?? undefined}
              title={
                session.active
                  ? `このセッションの画像（${session.image_count}枚）`
                  : "セッション未開始"
              }
            />
          </div>
        )}
        {tab === "patients" && (
          <PatientPanel mode="manage" session={session} onSessionChange={setSession} onToast={pushToast} />
        )}
        {tab === "settings" && <SettingsPanel onToast={pushToast} onWatcherChange={setWatcher} />}
      </main>

      <Toast items={toasts} />
    </div>
  );
}
