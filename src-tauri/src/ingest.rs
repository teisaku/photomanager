//! Image ingest pipeline.
//!
//! Flow: detected file -> hash source -> duplicate check -> copy to patient
//! folder -> hash copy and verify match -> insert DB record -> (optionally)
//! delete source.
//!
//! Patient folder layout: {storage_dir}/{YYYY}/{MM}/{DD}/{patient_id}/
//! File naming:           {patient_id}_{YYYYMMDD}_{HHMMSS}_{seq:03}.{ext}
//! Patient names (Japanese/Chinese) are never used in paths; only patient IDs.

use crate::db::{self, Db};
use crate::session::SessionState;
use crate::watcher::IngestEvent;
use chrono::Local;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

pub fn sha256_of_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path)
        .map_err(|e| format!("ファイルを開けません ({}): {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("読み込みエラー ({}): {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn build_dest_dir(storage_dir: &Path, patient_id: &str) -> PathBuf {
    let now = Local::now();
    storage_dir
        .join(now.format("%Y").to_string())
        .join(now.format("%m").to_string())
        .join(now.format("%d").to_string())
        .join(patient_id)
}

fn build_dest_filename(dest_dir: &Path, patient_id: &str, ext: &str) -> PathBuf {
    let now = Local::now();
    let stamp = now.format("%Y%m%d_%H%M%S").to_string();
    for seq in 1..=999 {
        let name = format!("{patient_id}_{stamp}_{seq:03}.{ext}");
        let candidate = dest_dir.join(&name);
        if !candidate.exists() {
            return candidate;
        }
    }
    // Extremely unlikely fallback
    dest_dir.join(format!(
        "{patient_id}_{stamp}_{}.{ext}",
        uuid::Uuid::new_v4()
    ))
}

/// Ingest a single stable file from the watch folder.
pub fn ingest_file(app: &AppHandle, source: &Path) -> Result<IngestEvent, String> {
    let source_str = source.to_string_lossy().into_owned();

    // Load current session + settings.
    let (patient_id, session_uuid) = {
        let session = app.state::<SessionState>();
        let guard = session.inner.lock().unwrap();
        match guard.as_ref() {
            Some(s) => (s.patient_id.clone(), s.session_uuid.clone()),
            None => {
                return Ok(IngestEvent {
                    status: "no_session".into(),
                    source_path: source_str,
                    stored_path: None,
                    message: Some(
                        "撮影セッションが開始されていないため、画像を登録できません。".into(),
                    ),
                    session_image_count: 0,
                })
            }
        }
    };

    let db = app.state::<Db>();

    // Skip files already processed (double-registration guard by path).
    {
        let conn = db.0.lock().unwrap();
        if db::is_file_processed(&conn, &source_str) {
            return Ok(IngestEvent {
                status: "duplicate".into(),
                source_path: source_str,
                stored_path: None,
                message: Some("既に処理済みのファイルです。".into()),
                session_image_count: db::count_images_in_session(&conn, &session_uuid),
            });
        }
    }

    let source_hash = sha256_of_file(source)?;

    // Content-level duplicate guard (same image for same patient).
    {
        let conn = db.0.lock().unwrap();
        if db::image_hash_exists(&conn, &source_hash, &patient_id) {
            let _ = db::mark_file_processed(&conn, &source_str, &source_hash);
            return Ok(IngestEvent {
                status: "duplicate".into(),
                source_path: source_str,
                stored_path: None,
                message: Some("同一内容の画像が既にこの患者に登録されています。".into()),
                session_image_count: db::count_images_in_session(&conn, &session_uuid),
            });
        }
    }

    // Resolve settings.
    let (storage_dir, delete_source, registered_user) = {
        let conn = db.0.lock().unwrap();
        let s = db::load_settings(&conn);
        let storage = s
            .storage_dir
            .ok_or_else(|| "保存先フォルダが設定されていません。設定画面で指定してください。".to_string())?;
        (PathBuf::from(storage), s.delete_source_after_copy, s.registered_user)
    };

    // Copy (never move) to patient folder.
    let dest_dir = build_dest_dir(&storage_dir, &patient_id);
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("保存先フォルダを作成できません ({}): {e}", dest_dir.display()))?;

    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpg")
        .to_ascii_lowercase();
    let dest_path = build_dest_filename(&dest_dir, &patient_id, &ext);

    fs::copy(source, &dest_path)
        .map_err(|e| format!("コピーに失敗しました ({} -> {}): {e}", source.display(), dest_path.display()))?;

    // Verify integrity: hash of copy must match hash of source.
    let dest_hash = sha256_of_file(&dest_path)?;
    if dest_hash != source_hash {
        let _ = fs::remove_file(&dest_path);
        return Err(format!(
            "コピー後のハッシュ値が一致しません。転送をやり直してください: {}",
            source.display()
        ));
    }

    // File capture time (best effort from filesystem metadata).
    let captured_at = fs::metadata(source)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| {
            let dt: chrono::DateTime<Local> = t.into();
            dt.format("%Y-%m-%d %H:%M:%S").to_string()
        });

    let original_filename = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "unknown".into());
    let treatment_date = Local::now().format("%Y-%m-%d").to_string();

    // Record in DB.
    let session_count = {
        let conn = db.0.lock().unwrap();
        db::insert_image(
            &conn,
            &patient_id,
            captured_at.as_deref(),
            &treatment_date,
            &original_filename,
            &dest_path.to_string_lossy(),
            &source_hash,
            &session_uuid,
            registered_user.as_deref(),
        )
        .map_err(|e| format!("データベース登録に失敗しました: {e}"))?;
        db::mark_file_processed(&conn, &source_str, &source_hash)
            .map_err(|e| format!("処理済み記録に失敗しました: {e}"))?;
        db::count_images_in_session(&conn, &session_uuid)
    };

    // Optionally delete source AFTER hash-verified copy + DB registration.
    if delete_source {
        if let Err(e) = fs::remove_file(source) {
            log::warn!("受信フォルダ側の削除に失敗: {} ({e})", source.display());
        }
    }

    // Touch session activity timestamp (for auto-end).
    {
        let session = app.state::<SessionState>();
        let mut guard = session.inner.lock().unwrap();
        if let Some(s) = guard.as_mut() {
            s.touch();
        }
    }

    Ok(IngestEvent {
        status: "registered".into(),
        source_path: source_str,
        stored_path: Some(dest_path.to_string_lossy().into_owned()),
        message: None,
        session_image_count: session_count,
    })
}
