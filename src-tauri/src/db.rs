//! SQLite database layer.
//!
//! Images themselves are NOT stored in SQLite; only metadata is.
//! The same schema is used on both Windows and macOS.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

pub struct Db(pub Mutex<Connection>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Patient {
    pub id: i64,
    pub patient_id: String,
    pub name: String,
    pub name_kana: Option<String>,
    pub birth_date: Option<String>,
    pub note: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoSession {
    pub id: i64,
    pub session_uuid: String,
    pub patient_id: String,
    pub patient_name: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub image_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageRecord {
    pub id: i64,
    pub patient_id: String,
    pub patient_name: String,
    pub captured_at: Option<String>,
    pub treatment_date: String,
    pub category: Option<String>,
    pub original_filename: String,
    pub stored_path: String,
    pub file_hash: String,
    pub session_uuid: String,
    pub registered_by: Option<String>,
    pub registered_at: String,
    pub deleted_at: Option<String>,
    pub backup_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub watch_dir: Option<String>,
    pub storage_dir: Option<String>,
    pub delete_source_after_copy: bool,
    pub session_auto_end_minutes: i64,
    pub registered_user: Option<String>,
}

pub fn open(db_path: &Path) -> Result<Connection, rusqlite::Error> {
    let conn = Connection::open(db_path)?;
    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS patients (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            patient_id    TEXT NOT NULL UNIQUE,
            name          TEXT NOT NULL,
            name_kana     TEXT,
            birth_date    TEXT,
            note          TEXT,
            created_at    TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
            updated_at    TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
        );

        CREATE TABLE IF NOT EXISTS photo_sessions (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            session_uuid  TEXT NOT NULL UNIQUE,
            patient_id    TEXT NOT NULL,
            started_at    TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
            ended_at      TEXT,
            FOREIGN KEY (patient_id) REFERENCES patients(patient_id)
        );

        CREATE TABLE IF NOT EXISTS images (
            id                 INTEGER PRIMARY KEY AUTOINCREMENT,
            patient_id         TEXT NOT NULL,
            captured_at        TEXT,
            treatment_date     TEXT NOT NULL,
            category           TEXT,
            original_filename  TEXT NOT NULL,
            stored_path        TEXT NOT NULL,
            file_hash          TEXT NOT NULL,
            session_uuid       TEXT NOT NULL,
            registered_by      TEXT,
            registered_at      TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
            deleted_at         TEXT,
            backup_status      TEXT NOT NULL DEFAULT 'none',
            FOREIGN KEY (patient_id) REFERENCES patients(patient_id)
        );

        CREATE UNIQUE INDEX IF NOT EXISTS idx_images_hash_patient
            ON images(file_hash, patient_id);
        CREATE INDEX IF NOT EXISTS idx_images_patient ON images(patient_id);
        CREATE INDEX IF NOT EXISTS idx_images_session ON images(session_uuid);

        CREATE TABLE IF NOT EXISTS processed_files (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            source_path  TEXT NOT NULL UNIQUE,
            file_hash    TEXT NOT NULL,
            processed_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
        );

        CREATE TABLE IF NOT EXISTS settings (
            key   TEXT PRIMARY KEY,
            value TEXT
        );
        "#,
    )?;
    Ok(conn)
}

// ---------- settings ----------

pub fn get_setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        params![key],
        |r| r.get::<_, Option<String>>(0),
    )
    .optional()
    .ok()
    .flatten()
    .flatten()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn load_settings(conn: &Connection) -> AppSettings {
    AppSettings {
        watch_dir: get_setting(conn, "watch_dir"),
        storage_dir: get_setting(conn, "storage_dir"),
        delete_source_after_copy: get_setting(conn, "delete_source_after_copy")
            .map(|v| v == "true")
            .unwrap_or(false),
        session_auto_end_minutes: get_setting(conn, "session_auto_end_minutes")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        registered_user: get_setting(conn, "registered_user"),
    }
}

// ---------- patients ----------

pub fn create_patient(
    conn: &Connection,
    patient_id: &str,
    name: &str,
    name_kana: Option<&str>,
    birth_date: Option<&str>,
    note: Option<&str>,
) -> Result<Patient, String> {
    conn.execute(
        "INSERT INTO patients (patient_id, name, name_kana, birth_date, note)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![patient_id, name, name_kana, birth_date, note],
    )
    .map_err(|e| match e {
        rusqlite::Error::SqliteFailure(err, _)
            if err.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            format!("患者ID「{}」は既に登録されています。", patient_id)
        }
        other => other.to_string(),
    })?;
    get_patient(conn, patient_id).map_err(|e| e.to_string())?.ok_or_else(|| "登録直後の患者が見つかりません。".to_string())
}

pub fn get_patient(conn: &Connection, patient_id: &str) -> Result<Option<Patient>, rusqlite::Error> {
    conn.query_row(
        "SELECT id, patient_id, name, name_kana, birth_date, note, created_at, updated_at
         FROM patients WHERE patient_id = ?1",
        params![patient_id],
        row_to_patient,
    )
    .optional()
}

pub fn search_patients(conn: &Connection, query: &str) -> Result<Vec<Patient>, rusqlite::Error> {
    let like = format!("%{}%", query.trim());
    let mut stmt = conn.prepare(
        "SELECT id, patient_id, name, name_kana, birth_date, note, created_at, updated_at
         FROM patients
         WHERE patient_id LIKE ?1 OR name LIKE ?1 OR IFNULL(name_kana,'') LIKE ?1
         ORDER BY updated_at DESC
         LIMIT 200",
    )?;
    let rows = stmt.query_map(params![like], row_to_patient)?;
    rows.collect()
}

pub fn update_patient(
    conn: &Connection,
    patient_id: &str,
    name: &str,
    name_kana: Option<&str>,
    birth_date: Option<&str>,
    note: Option<&str>,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE patients SET name = ?2, name_kana = ?3, birth_date = ?4, note = ?5,
         updated_at = datetime('now', 'localtime') WHERE patient_id = ?1",
        params![patient_id, name, name_kana, birth_date, note],
    )?;
    Ok(())
}

fn row_to_patient(row: &rusqlite::Row) -> Result<Patient, rusqlite::Error> {
    Ok(Patient {
        id: row.get(0)?,
        patient_id: row.get(1)?,
        name: row.get(2)?,
        name_kana: row.get(3)?,
        birth_date: row.get(4)?,
        note: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

// ---------- sessions ----------

pub fn start_session(
    conn: &Connection,
    session_uuid: &str,
    patient_id: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT INTO photo_sessions (session_uuid, patient_id) VALUES (?1, ?2)",
        params![session_uuid, patient_id],
    )?;
    Ok(())
}

pub fn end_session(conn: &Connection, session_uuid: &str) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE photo_sessions SET ended_at = datetime('now', 'localtime')
         WHERE session_uuid = ?1 AND ended_at IS NULL",
        params![session_uuid],
    )?;
    Ok(())
}

#[allow(dead_code)]
pub fn get_session(conn: &Connection, session_uuid: &str) -> Result<Option<PhotoSession>, rusqlite::Error> {
    conn.query_row(
        "SELECT s.id, s.session_uuid, s.patient_id, p.name, s.started_at, s.ended_at,
                (SELECT COUNT(*) FROM images i WHERE i.session_uuid = s.session_uuid AND i.deleted_at IS NULL)
         FROM photo_sessions s
         JOIN patients p ON p.patient_id = s.patient_id
         WHERE s.session_uuid = ?1",
        params![session_uuid],
        |row| {
            Ok(PhotoSession {
                id: row.get(0)?,
                session_uuid: row.get(1)?,
                patient_id: row.get(2)?,
                patient_name: row.get(3)?,
                started_at: row.get(4)?,
                ended_at: row.get(5)?,
                image_count: row.get(6)?,
            })
        },
    )
    .optional()
}

// ---------- images ----------

#[allow(clippy::too_many_arguments)]
pub fn insert_image(
    conn: &Connection,
    patient_id: &str,
    captured_at: Option<&str>,
    treatment_date: &str,
    original_filename: &str,
    stored_path: &str,
    file_hash: &str,
    session_uuid: &str,
    registered_by: Option<&str>,
) -> Result<i64, rusqlite::Error> {
    conn.execute(
        "INSERT INTO images (patient_id, captured_at, treatment_date, original_filename,
                             stored_path, file_hash, session_uuid, registered_by)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            patient_id,
            captured_at,
            treatment_date,
            original_filename,
            stored_path,
            file_hash,
            session_uuid,
            registered_by
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn image_hash_exists(conn: &Connection, file_hash: &str, patient_id: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM images WHERE file_hash = ?1 AND patient_id = ?2 AND deleted_at IS NULL",
        params![file_hash, patient_id],
        |_| Ok(()),
    )
    .optional()
    .map(|o| o.is_some())
    .unwrap_or(false)
}

pub fn is_file_processed(conn: &Connection, source_path: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM processed_files WHERE source_path = ?1",
        params![source_path],
        |_| Ok(()),
    )
    .optional()
    .map(|o| o.is_some())
    .unwrap_or(false)
}

pub fn mark_file_processed(
    conn: &Connection,
    source_path: &str,
    file_hash: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT OR IGNORE INTO processed_files (source_path, file_hash) VALUES (?1, ?2)",
        params![source_path, file_hash],
    )?;
    Ok(())
}

pub fn list_images(
    conn: &Connection,
    patient_id: Option<&str>,
    session_uuid: Option<&str>,
) -> Result<Vec<ImageRecord>, rusqlite::Error> {
    let mut sql = String::from(
        "SELECT i.id, i.patient_id, p.name, i.captured_at, i.treatment_date, i.category,
                i.original_filename, i.stored_path, i.file_hash, i.session_uuid,
                i.registered_by, i.registered_at, i.deleted_at, i.backup_status
         FROM images i JOIN patients p ON p.patient_id = i.patient_id
         WHERE i.deleted_at IS NULL",
    );
    let mut args: Vec<String> = Vec::new();
    if let Some(pid) = patient_id {
        args.push(pid.to_string());
        sql.push_str(&format!(" AND i.patient_id = ?{}", args.len()));
    }
    if let Some(sid) = session_uuid {
        args.push(sid.to_string());
        sql.push_str(&format!(" AND i.session_uuid = ?{}", args.len()));
    }
    sql.push_str(" ORDER BY i.registered_at DESC LIMIT 500");

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), |row| {
        Ok(ImageRecord {
            id: row.get(0)?,
            patient_id: row.get(1)?,
            patient_name: row.get(2)?,
            captured_at: row.get(3)?,
            treatment_date: row.get(4)?,
            category: row.get(5)?,
            original_filename: row.get(6)?,
            stored_path: row.get(7)?,
            file_hash: row.get(8)?,
            session_uuid: row.get(9)?,
            registered_by: row.get(10)?,
            registered_at: row.get(11)?,
            deleted_at: row.get(12)?,
            backup_status: row.get(13)?,
        })
    })?;
    rows.collect()
}

pub fn count_images_in_session(conn: &Connection, session_uuid: &str) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM images WHERE session_uuid = ?1 AND deleted_at IS NULL",
        params![session_uuid],
        |r| r.get(0),
    )
    .unwrap_or(0)
}
