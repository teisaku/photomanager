//! Tauri commands exposed to the React frontend.

use crate::db::{self, AppSettings, Db, ImageRecord, Patient};
use crate::session::{ActiveSession, SessionInfo, SessionState};
use crate::watcher::{self, WatcherStatus};
use chrono::Local;
use std::path::PathBuf;
use std::time::Instant;
use tauri::{AppHandle, Emitter, State};

// ---------- settings ----------

#[tauri::command]
pub fn get_settings(db: State<Db>) -> AppSettings {
    let conn = db.0.lock().unwrap();
    db::load_settings(&conn)
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    db: State<Db>,
    watch_dir: Option<String>,
    storage_dir: Option<String>,
    delete_source_after_copy: bool,
    session_auto_end_minutes: i64,
    registered_user: Option<String>,
) -> Result<AppSettings, String> {
    {
        let conn = db.0.lock().unwrap();
        if let Some(ref w) = watch_dir {
            db::set_setting(&conn, "watch_dir", w).map_err(|e| e.to_string())?;
        }
        if let Some(ref s) = storage_dir {
            db::set_setting(&conn, "storage_dir", s).map_err(|e| e.to_string())?;
        }
        db::set_setting(
            &conn,
            "delete_source_after_copy",
            if delete_source_after_copy { "true" } else { "false" },
        )
        .map_err(|e| e.to_string())?;
        db::set_setting(
            &conn,
            "session_auto_end_minutes",
            &session_auto_end_minutes.to_string(),
        )
        .map_err(|e| e.to_string())?;
        if let Some(ref u) = registered_user {
            db::set_setting(&conn, "registered_user", u).map_err(|e| e.to_string())?;
        }
    }

    // Restart the watcher if the watch dir changed and watching is active.
    if let Some(w) = watch_dir {
        let currently_active = watcher::status(&app).active;
        if currently_active {
            watcher::start(&app, PathBuf::from(&w))?;
        }
    }

    let conn = db.0.lock().unwrap();
    Ok(db::load_settings(&conn))
}

// ---------- patients ----------

#[tauri::command]
pub fn create_patient(
    db: State<Db>,
    patient_id: String,
    name: String,
    name_kana: Option<String>,
    birth_date: Option<String>,
    note: Option<String>,
) -> Result<Patient, String> {
    let pid = patient_id.trim();
    let name = name.trim();
    if pid.is_empty() {
        return Err("患者IDを入力してください。".into());
    }
    if name.is_empty() {
        return Err("患者氏名を入力してください。".into());
    }
    if !pid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("患者IDには半角英数字・ハイフン・アンダースコアのみ使用できます。".into());
    }
    let conn = db.0.lock().unwrap();
    db::create_patient(
        &conn,
        pid,
        name,
        name_kana.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        birth_date.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        note.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    )
}

#[tauri::command]
pub fn search_patients(db: State<Db>, query: String) -> Result<Vec<Patient>, String> {
    let conn = db.0.lock().unwrap();
    db::search_patients(&conn, &query).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_patient(
    db: State<Db>,
    patient_id: String,
    name: String,
    name_kana: Option<String>,
    birth_date: Option<String>,
    note: Option<String>,
) -> Result<(), String> {
    let conn = db.0.lock().unwrap();
    db::update_patient(
        &conn,
        &patient_id,
        name.trim(),
        name_kana.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        birth_date.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        note.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    )
    .map_err(|e| e.to_string())
}

// ---------- session ----------

#[tauri::command]
pub fn start_photo_session(
    app: AppHandle,
    db: State<Db>,
    session: State<SessionState>,
    patient_id: String,
) -> Result<SessionInfo, String> {
    // Refuse if another session is running (frontend shows the
    // patient-switch confirmation dialog and ends it explicitly first).
    {
        let guard = session.inner.lock().unwrap();
        if let Some(active) = guard.as_ref() {
            if active.patient_id != patient_id {
                return Err(format!(
                    "現在、患者「{}（{}）」の撮影セッションが進行中です。先にセッションを終了してください。",
                    active.patient_name, active.patient_id
                ));
            }
            // Same patient: keep the existing session.
            return Ok(current_session_info(&db, &session));
        }
    }

    let patient = {
        let conn = db.0.lock().unwrap();
        db::get_patient(&conn, &patient_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("患者ID「{}」が見つかりません。", patient_id))?
    };

    let session_uuid = uuid::Uuid::new_v4().to_string();
    {
        let conn = db.0.lock().unwrap();
        db::start_session(&conn, &session_uuid, &patient.patient_id).map_err(|e| e.to_string())?;
    }

    let started_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    {
        let mut guard = session.inner.lock().unwrap();
        *guard = Some(ActiveSession {
            session_uuid,
            patient_id: patient.patient_id.clone(),
            patient_name: patient.name.clone(),
            started_at,
            last_activity: Instant::now(),
        });
    }

    let info = current_session_info(&db, &session);
    let _ = app.emit("session-changed", &info);
    Ok(info)
}

#[tauri::command]
pub fn end_photo_session(
    app: AppHandle,
    db: State<Db>,
    session: State<SessionState>,
) -> Result<SessionInfo, String> {
    let uuid = {
        let mut guard = session.inner.lock().unwrap();
        guard.take().map(|s| s.session_uuid)
    };
    if let Some(uuid) = uuid {
        let conn = db.0.lock().unwrap();
        db::end_session(&conn, &uuid).map_err(|e| e.to_string())?;
    }
    let info = SessionInfo::inactive();
    let _ = app.emit("session-changed", &info);
    Ok(info)
}

#[tauri::command]
pub fn get_session_info(db: State<Db>, session: State<SessionState>) -> SessionInfo {
    current_session_info(&db, &session)
}

fn current_session_info(db: &State<Db>, session: &State<SessionState>) -> SessionInfo {
    let guard = session.inner.lock().unwrap();
    match guard.as_ref() {
        Some(s) => {
            let conn = db.0.lock().unwrap();
            SessionInfo {
                active: true,
                session_uuid: Some(s.session_uuid.clone()),
                patient_id: Some(s.patient_id.clone()),
                patient_name: Some(s.patient_name.clone()),
                started_at: Some(s.started_at.clone()),
                image_count: db::count_images_in_session(&conn, &s.session_uuid),
            }
        }
        None => SessionInfo::inactive(),
    }
}

// ---------- watcher ----------

#[tauri::command]
pub fn start_watching(app: AppHandle, db: State<Db>) -> Result<WatcherStatus, String> {
    let watch_dir = {
        let conn = db.0.lock().unwrap();
        db::get_setting(&conn, "watch_dir")
            .ok_or_else(|| "監視フォルダが設定されていません。設定画面で指定してください。".to_string())?
    };
    watcher::start(&app, PathBuf::from(watch_dir))?;
    Ok(watcher::status(&app))
}

#[tauri::command]
pub fn stop_watching(app: AppHandle) -> WatcherStatus {
    watcher::stop(&app);
    watcher::status(&app)
}

#[tauri::command]
pub fn get_watcher_status(app: AppHandle) -> WatcherStatus {
    watcher::status(&app)
}

// ---------- images ----------

#[tauri::command]
pub fn list_images(
    db: State<Db>,
    patient_id: Option<String>,
    session_uuid: Option<String>,
) -> Result<Vec<ImageRecord>, String> {
    let conn = db.0.lock().unwrap();
    db::list_images(&conn, patient_id.as_deref(), session_uuid.as_deref())
        .map_err(|e| e.to_string())
}

/// Read an image file and return it as a base64 data URL for thumbnail display.
/// (NEF/HEIF may not render in the webview; the frontend falls back to a
/// placeholder for unsupported formats.)
#[tauri::command]
pub fn read_image_base64(path: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "tif" | "tiff" => "image/tiff",
        "heif" | "heic" => "image/heif",
        _ => return Err(format!("unsupported: {ext}")),
    };
    let bytes = std::fs::read(&p).map_err(|e| format!("画像を読み込めません: {e}"))?;
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}
