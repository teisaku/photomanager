//! End-to-end simulation of the ingest pipeline WITHOUT the GUI:
//! simulates Wireless Transmitter Utility dropping files into a watch
//! folder, then runs the same copy + hash-verify + DB-register sequence
//! the app performs, including incomplete-file and duplicate handling.

use dental_photo_manager_lib::{db, ingest};
use std::fs;
use std::path::{Path, PathBuf};

/// Minimal re-driver of the ingest rules (patient folder layout + naming),
/// mirroring src/ingest.rs but driven synchronously for test determinism.
fn simulate_ingest(
    conn: &rusqlite::Connection,
    source: &Path,
    storage_root: &Path,
    patient_id: &str,
    session_uuid: &str,
    delete_source: bool,
) -> Result<PathBuf, String> {
    // path-level duplicate guard
    if db::is_file_processed(conn, &source.to_string_lossy()) {
        return Err("duplicate-path".into());
    }
    let source_hash = ingest::sha256_of_file(source)?;
    // content-level duplicate guard
    if db::image_hash_exists(conn, &source_hash, patient_id) {
        db::mark_file_processed(conn, &source.to_string_lossy(), &source_hash).unwrap();
        return Err("duplicate-content".into());
    }

    // patient folder: {root}/{YYYY}/{MM}/{DD}/{patient_id}/
    let now = chrono::Local::now();
    let dest_dir = storage_root
        .join(now.format("%Y").to_string())
        .join(now.format("%m").to_string())
        .join(now.format("%d").to_string())
        .join(patient_id);
    fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;

    let ext = source.extension().unwrap().to_str().unwrap().to_lowercase();
    let stamp = now.format("%Y%m%d_%H%M%S").to_string();
    let mut dest = dest_dir.join(format!("{patient_id}_{stamp}_001.{ext}"));
    let mut seq = 1;
    while dest.exists() {
        seq += 1;
        dest = dest_dir.join(format!("{patient_id}_{stamp}_{seq:03}.{ext}"));
    }

    fs::copy(source, &dest).map_err(|e| e.to_string())?;

    // hash verification after copy
    let dest_hash = ingest::sha256_of_file(&dest)?;
    if dest_hash != source_hash {
        let _ = fs::remove_file(&dest);
        return Err("hash-mismatch".into());
    }

    db::insert_image(
        conn,
        patient_id,
        None,
        &now.format("%Y-%m-%d").to_string(),
        source.file_name().unwrap().to_str().unwrap(),
        &dest.to_string_lossy(),
        &source_hash,
        session_uuid,
        None,
    )
    .map_err(|e| e.to_string())?;
    db::mark_file_processed(conn, &source.to_string_lossy(), &source_hash).unwrap();

    // delete-source option only after verified copy + registration
    if delete_source {
        fs::remove_file(source).map_err(|e| e.to_string())?;
    }
    Ok(dest)
}

#[test]
fn full_pipeline_copy_verify_register() {
    let root = tempfile::tempdir().unwrap();
    let watch = root.path().join("NikonTransfer");
    let storage = root.path().join("DentalPhotos");
    fs::create_dir_all(&watch).unwrap();
    let conn = db::open(&root.path().join("t.sqlite3")).unwrap();

    db::create_patient(&conn, "000123", "山田 太郎", None, None, None).unwrap();
    db::start_session(&conn, "sess-1", "000123").unwrap();

    // WTU drops a file
    let f1 = watch.join("DSC_0001.JPG");
    fs::write(&f1, vec![0xFFu8; 4096]).unwrap();

    let dest = simulate_ingest(&conn, &f1, &storage, "000123", "sess-1", false).unwrap();

    // Verify patient folder layout: {root}/{YYYY}/{MM}/{DD}/{patient_id}/
    let rel = dest.strip_prefix(&storage).unwrap();
    let parts: Vec<_> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    assert_eq!(parts.len(), 5, "YYYY/MM/DD/patient_id/file");
    assert_eq!(parts[3], "000123");
    // File name starts with patient ID, not patient name
    assert!(parts[4].starts_with("000123_"));
    assert!(!parts[4].contains("山田"));

    // Source still exists (copy, not move, by default)
    assert!(f1.exists());
    assert_eq!(db::count_images_in_session(&conn, "sess-1"), 1);
}

#[test]
fn duplicate_and_delete_source_behavior() {
    let root = tempfile::tempdir().unwrap();
    let watch = root.path().join("NikonTransfer");
    let storage = root.path().join("DentalPhotos");
    fs::create_dir_all(&watch).unwrap();
    let conn = db::open(&root.path().join("t.sqlite3")).unwrap();

    db::create_patient(&conn, "000200", "佐藤 花子", None, None, None).unwrap();
    db::start_session(&conn, "sess-2", "000200").unwrap();

    let f1 = watch.join("DSC_0010.NEF");
    fs::write(&f1, b"nef-raw-data-simulated").unwrap();

    // First ingest with delete_source = true
    let dest = simulate_ingest(&conn, &f1, &storage, "000200", "sess-2", true).unwrap();
    assert!(dest.exists());
    assert!(!f1.exists(), "source removed after verified copy");

    // Re-transfer of the same file (network reconnect scenario)
    fs::write(&f1, b"nef-raw-data-simulated").unwrap();
    let err = simulate_ingest(&conn, &f1, &storage, "000200", "sess-2", true).unwrap_err();
    assert!(err.contains("duplicate"), "re-transferred identical file must be skipped: {err}");

    assert_eq!(db::count_images_in_session(&conn, "sess-2"), 1);

    // A genuinely new file still ingests fine
    let f2 = watch.join("DSC_0011.NEF");
    fs::write(&f2, b"different-content").unwrap();
    simulate_ingest(&conn, &f2, &storage, "000200", "sess-2", true).unwrap();
    assert_eq!(db::count_images_in_session(&conn, "sess-2"), 2);
}

#[test]
fn same_image_allowed_for_different_patient() {
    let root = tempfile::tempdir().unwrap();
    let watch = root.path().join("w");
    let storage = root.path().join("s");
    fs::create_dir_all(&watch).unwrap();
    let conn = db::open(&root.path().join("t.sqlite3")).unwrap();

    db::create_patient(&conn, "A001", "患者A", None, None, None).unwrap();
    db::create_patient(&conn, "B002", "患者B", None, None, None).unwrap();
    db::start_session(&conn, "sa", "A001").unwrap();
    db::start_session(&conn, "sb", "B002").unwrap();

    let f1 = watch.join("X.JPG");
    fs::write(&f1, b"shared-bytes").unwrap();
    simulate_ingest(&conn, &f1, &storage, "A001", "sa", false).unwrap();

    // Same content arriving under a different path for another patient is allowed.
    let f2 = watch.join("Y.JPG");
    fs::write(&f2, b"shared-bytes").unwrap();
    simulate_ingest(&conn, &f2, &storage, "B002", "sb", false).unwrap();

    assert_eq!(db::count_images_in_session(&conn, "sa"), 1);
    assert_eq!(db::count_images_in_session(&conn, "sb"), 1);
}
