import { SessionInfo, WatcherStatus } from "../api";

interface Props {
  session: SessionInfo;
  watcher: WatcherStatus;
  onEndSession: () => void;
  onToggleWatch: () => void;
}

/**
 * Always-visible top bar showing:
 * - current patient ID / name being photographed
 * - session start time
 * - number of images received in this session
 * - Nikon receive-folder watch status
 */
export function SessionHeader({ session, watcher, onEndSession, onToggleWatch }: Props) {
  return (
    <header className={`session-header ${session.active ? "active" : ""}`}>
      <div className="session-header-main">
        {session.active ? (
          <>
            <span className="badge badge-recording">撮影中</span>
            <span className="patient-label">
              <strong>{session.patient_id}</strong> {session.patient_name} 様
            </span>
            <span className="meta">開始 {session.started_at}</span>
            <span className="meta">受信 {session.image_count} 枚</span>
            <button className="btn btn-danger btn-sm" onClick={onEndSession}>
              セッション終了
            </button>
          </>
        ) : (
          <span className="patient-label muted">撮影セッションは開始されていません</span>
        )}
      </div>
      <div className="session-header-watch">
        <span className={`dot ${watcher.active ? "dot-on" : "dot-off"}`} />
        <span className="meta">
          {watcher.active
            ? `監視中: ${watcher.watch_dir ?? ""}`
            : "受信フォルダ監視 停止中"}
        </span>
        <button className="btn btn-sm" onClick={onToggleWatch}>
          {watcher.active ? "監視停止" : "監視開始"}
        </button>
      </div>
    </header>
  );
}
