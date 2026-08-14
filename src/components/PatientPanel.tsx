import { useEffect, useState } from "react";
import { api, Patient, SessionInfo } from "../api";
import { ToastItem } from "./Toast";

interface Props {
  mode: "capture" | "manage";
  session: SessionInfo;
  onSessionChange: (s: SessionInfo) => void;
  onToast: (kind: ToastItem["kind"], text: string) => void;
}

export function PatientPanel({ mode, session, onSessionChange, onToast }: Props) {
  const [query, setQuery] = useState("");
  const [patients, setPatients] = useState<Patient[]>([]);
  const [showForm, setShowForm] = useState(false);
  const [form, setForm] = useState({
    patientId: "",
    name: "",
    nameKana: "",
    birthDate: "",
    note: "",
  });
  const [confirmTarget, setConfirmTarget] = useState<Patient | null>(null);

  const doSearch = async (q: string) => {
    try {
      setPatients(await api.searchPatients(q));
    } catch (e) {
      onToast("error", String(e));
    }
  };

  useEffect(() => {
    doSearch("");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleRegister = async () => {
    try {
      const p = await api.createPatient({
        patientId: form.patientId,
        name: form.name,
        nameKana: form.nameKana || undefined,
        birthDate: form.birthDate || undefined,
        note: form.note || undefined,
      });
      onToast("success", `患者「${p.name}（${p.patient_id}）」を登録しました。`);
      setShowForm(false);
      setForm({ patientId: "", name: "", nameKana: "", birthDate: "", note: "" });
      doSearch(query);
    } catch (e) {
      onToast("error", String(e));
    }
  };

  const startSessionFor = async (p: Patient) => {
    try {
      const info = await api.startSession(p.patient_id);
      onSessionChange(info);
      onToast("success", `「${p.name}（${p.patient_id}）」の撮影セッションを開始しました。`);
    } catch (e) {
      onToast("error", String(e));
    }
  };

  /** Patient mix-up prevention: switching patients requires confirmation. */
  const requestStartSession = (p: Patient) => {
    if (session.active && session.patient_id !== p.patient_id) {
      setConfirmTarget(p);
    } else {
      startSessionFor(p);
    }
  };

  const confirmSwitch = async () => {
    if (!confirmTarget) return;
    try {
      await api.endSession();
      await startSessionFor(confirmTarget);
    } catch (e) {
      onToast("error", String(e));
    } finally {
      setConfirmTarget(null);
    }
  };

  return (
    <section className="patient-panel">
      <div className="panel-header">
        <h2>{mode === "capture" ? "患者を選択して撮影開始" : "患者管理"}</h2>
        <button className="btn btn-sm" onClick={() => setShowForm((v) => !v)}>
          {showForm ? "閉じる" : "新規患者登録"}
        </button>
      </div>

      {showForm && (
        <div className="patient-form">
          <label>
            患者ID（必須・半角英数字）
            <input
              value={form.patientId}
              onChange={(e) => setForm({ ...form, patientId: e.target.value })}
              placeholder="例: 000123"
            />
          </label>
          <label>
            氏名（必須）
            <input
              value={form.name}
              onChange={(e) => setForm({ ...form, name: e.target.value })}
              placeholder="例: 山田 太郎"
            />
          </label>
          <label>
            フリガナ
            <input
              value={form.nameKana}
              onChange={(e) => setForm({ ...form, nameKana: e.target.value })}
              placeholder="例: ヤマダ タロウ"
            />
          </label>
          <label>
            生年月日
            <input
              type="date"
              value={form.birthDate}
              onChange={(e) => setForm({ ...form, birthDate: e.target.value })}
            />
          </label>
          <label>
            メモ
            <input
              value={form.note}
              onChange={(e) => setForm({ ...form, note: e.target.value })}
            />
          </label>
          <button className="btn btn-primary" onClick={handleRegister}>
            登録する
          </button>
        </div>
      )}

      <div className="search-row">
        <input
          className="search-input"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            doSearch(e.target.value);
          }}
          placeholder="患者ID・氏名・フリガナで検索"
        />
      </div>

      <ul className="patient-list">
        {patients.map((p) => (
          <li key={p.patient_id} className="patient-item">
            <div className="patient-info">
              <strong>{p.patient_id}</strong>
              <span>{p.name}</span>
              {p.name_kana && <span className="muted">（{p.name_kana}）</span>}
            </div>
            <button
              className={`btn btn-sm ${
                session.active && session.patient_id === p.patient_id
                  ? "btn-current"
                  : "btn-primary"
              }`}
              disabled={session.active && session.patient_id === p.patient_id}
              onClick={() => requestStartSession(p)}
            >
              {session.active && session.patient_id === p.patient_id
                ? "撮影中"
                : "撮影開始"}
            </button>
          </li>
        ))}
        {patients.length === 0 && <li className="muted empty">該当する患者がいません</li>}
      </ul>

      {confirmTarget && (
        <div className="modal-backdrop">
          <div className="modal">
            <h3>患者の切り替え確認</h3>
            <p>
              現在 <strong>{session.patient_name}（{session.patient_id}）</strong>{" "}
              の撮影セッションが進行中です。
            </p>
            <p>
              セッションを終了して{" "}
              <strong>
                {confirmTarget.name}（{confirmTarget.patient_id}）
              </strong>{" "}
              の撮影を開始しますか？
            </p>
            <p className="warn-text">患者の取り違えにご注意ください。</p>
            <div className="modal-actions">
              <button className="btn" onClick={() => setConfirmTarget(null)}>
                キャンセル
              </button>
              <button className="btn btn-danger" onClick={confirmSwitch}>
                切り替えて開始
              </button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
