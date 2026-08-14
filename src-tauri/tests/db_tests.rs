//! Integration tests for the SQLite layer and file-hash pipeline.

use dental_photo_manager_lib::db;
use dental_photo_manager_lib::ingest;

fn temp_db() -> (tempfile::TempDir, rusqlite::Connection) {
    let dir = tempfile::tempdir().unwrap();
    let conn = db::open(&dir.path().join("test.sqlite3")).unwrap();
    (dir, conn)
}

#[test]
fn patient_crud_and_search() {
    let (_dir, conn) = temp_db();

    let p = db::create_patient(
        &conn,
        "000123",
        "山田 太郎",
        Some("ヤマダ タロウ"),
        Some("1980-01-01"),
        None,
    )
    .unwrap();
    assert_eq!(p.patient_id, "000123");
    assert_eq!(p.name, "山田 太郎");

    // Duplicate patient ID must be rejected with a Japanese message.
    let dup = db::create_patient(&conn, "000123", "別人", None, None, None);
    assert!(dup.is_err());
    assert!(dup.unwrap_err().contains("既に登録"));

    // Search by ID fragment, name, kana.
    assert_eq!(db::search_patients(&conn, "123").unwrap().len(), 1);
    assert_eq!(db::search_patients(&conn, "山田").unwrap().len(), 1);
    assert_eq!(db::search_patients(&conn, "ヤマダ").unwrap().len(), 1);
    assert_eq!(db::search_patients(&conn, "存在しない").unwrap().len(), 0);
}

#[test]
fn session_lifecycle_and_image_registration() {
    let (_dir, conn) = temp_db();
    db::create_patient(&conn, "000200", "佐藤 花子", None, None, None).unwrap();

    let uuid = "test-session-uuid";
    db::start_session(&conn, uuid, "000200").unwrap();

    let s = db::get_session(&conn, uuid).unwrap().unwrap();
    assert!(s.ended_at.is_none());
    assert_eq!(s.patient_name, "佐藤 花子");
    assert_eq!(s.image_count, 0);

    // Register two images.
    db::insert_image(
        &conn,
        "000200",
        Some("2026-07-31 14:30:52"),
        "2026-07-31",
        "DSC_0001.JPG",
        "/storage/2026/07/31/000200/000200_20260731_143052_001.jpg",
        "hash-aaa",
        uuid,
        Some("受付A"),
    )
    .unwrap();
    db::insert_image(
        &conn,
        "000200",
        None,
        "2026-07-31",
        "DSC_0002.JPG",
        "/storage/2026/07/31/000200/000200_20260731_143100_001.jpg",
        "hash-bbb",
        uuid,
        None,
    )
    .unwrap();

    assert_eq!(db::count_images_in_session(&conn, uuid), 2);

    // Content-duplicate guard.
    assert!(db::image_hash_exists(&conn, "hash-aaa", "000200"));
    assert!(!db::image_hash_exists(&conn, "hash-aaa", "999999"));

    // End session.
    db::end_session(&conn, uuid).unwrap();
    let s = db::get_session(&conn, uuid).unwrap().unwrap();
    assert!(s.ended_at.is_some());

    // Listing by patient and by session.
    let by_patient = db::list_images(&conn, Some("000200"), None).unwrap();
    assert_eq!(by_patient.len(), 2);
    let by_session = db::list_images(&conn, None, Some(uuid)).unwrap();
    assert_eq!(by_session.len(), 2);
    assert_eq!(by_session[0].patient_name, "佐藤 花子");
}

#[test]
fn processed_file_guard() {
    let (_dir, conn) = temp_db();
    let path = "/watch/DSC_0001.JPG";
    assert!(!db::is_file_processed(&conn, path));
    db::mark_file_processed(&conn, path, "hash-x").unwrap();
    assert!(db::is_file_processed(&conn, path));
    // Idempotent.
    db::mark_file_processed(&conn, path, "hash-x").unwrap();
}

#[test]
fn settings_roundtrip() {
    let (_dir, conn) = temp_db();
    let defaults = db::load_settings(&conn);
    assert!(defaults.watch_dir.is_none());
    assert!(!defaults.delete_source_after_copy);
    assert_eq!(defaults.session_auto_end_minutes, 0);

    db::set_setting(&conn, "watch_dir", "/Users/x/Pictures/NikonTransfer").unwrap();
    db::set_setting(&conn, "storage_dir", "/Users/Shared/DentalPhotos").unwrap();
    db::set_setting(&conn, "delete_source_after_copy", "true").unwrap();
    db::set_setting(&conn, "session_auto_end_minutes", "30").unwrap();

    let s = db::load_settings(&conn);
    assert_eq!(s.watch_dir.as_deref(), Some("/Users/x/Pictures/NikonTransfer"));
    assert_eq!(s.storage_dir.as_deref(), Some("/Users/Shared/DentalPhotos"));
    assert!(s.delete_source_after_copy);
    assert_eq!(s.session_auto_end_minutes, 30);
}

#[test]
fn sha256_hash_matches_after_copy() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("source.jpg");
    std::fs::write(&src, b"fake jpeg content for hash test").unwrap();

    let h1 = ingest::sha256_of_file(&src).unwrap();

    let dst = dir.path().join("copy.jpg");
    std::fs::copy(&src, &dst).unwrap();
    let h2 = ingest::sha256_of_file(&dst).unwrap();
    assert_eq!(h1, h2, "コピー後のハッシュ値が一致すること");

    // Corrupt copy must not match.
    std::fs::write(&dst, b"corrupted").unwrap();
    let h3 = ingest::sha256_of_file(&dst).unwrap();
    assert_ne!(h1, h3);
}

#[test]
fn patient_id_validation_rules() {
    // Same rule as commands::create_patient.
    let valid = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    assert!(valid("000123"));
    assert!(valid("P-2026_001"));
    assert!(!valid("山田123"));
    assert!(!valid("00 123"));
    assert!(!valid("a/b"));
}
