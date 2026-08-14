//! Nikon receive-folder watcher.
//!
//! Uses OS-native file watching (`notify` crate: FSEvents on macOS,
//! ReadDirectoryChangesW on Windows, inotify on Linux) plus a periodic
//! rescan so files that arrive while the app is stopped, or after a
//! network interruption, are still picked up.
//!
//! Incomplete-file protection:
//! - a file is only ingested after its size has been stable for
//!   `STABLE_CHECKS` consecutive polls of `POLL_INTERVAL_MS`
//! - temporary files (hidden files, .tmp, .part, .crdownload, etc.) are ignored
//! - files already recorded in `processed_files` are skipped (no double import)

use crate::db::{self, Db};
use crate::ingest;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const POLL_INTERVAL_MS: u64 = 700;
const STABLE_CHECKS: u32 = 3;
const RESCAN_INTERVAL_SECS: u64 = 15;

const SUPPORTED_EXTENSIONS: &[&str] = &["jpg", "jpeg", "heif", "heic", "tif", "tiff", "nef"];

#[derive(Default)]
pub struct WatcherState {
    pub inner: Mutex<Option<WatcherHandle>>,
}

pub struct WatcherHandle {
    pub watch_dir: PathBuf,
    stop_flag: Arc<AtomicBool>,
    _watcher: RecommendedWatcher,
}

#[derive(Debug, Clone, Serialize)]
pub struct WatcherStatus {
    pub active: bool,
    pub watch_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IngestEvent {
    pub status: String, // "registered" | "duplicate" | "no_session" | "error"
    pub source_path: String,
    pub stored_path: Option<String>,
    pub message: Option<String>,
    pub session_image_count: i64,
}

fn is_supported_image(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    SUPPORTED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
}

fn is_temporary(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    name.starts_with('.')
        || name.starts_with("~$")
        || name.ends_with(".tmp")
        || name.ends_with(".part")
        || name.ends_with(".partial")
        || name.ends_with(".crdownload")
        || name.ends_with(".download")
}

/// Start watching `watch_dir`. Any previous watcher is stopped first.
pub fn start(app: &AppHandle, watch_dir: PathBuf) -> Result<(), String> {
    if !watch_dir.is_dir() {
        return Err(format!(
            "監視フォルダが見つかりません: {}",
            watch_dir.display()
        ));
    }

    stop(app);

    let stop_flag = Arc::new(AtomicBool::new(false));

    // Pending files awaiting size-stability confirmation.
    // path -> (last_size, consecutive_stable_count)
    let pending: Arc<Mutex<HashMap<PathBuf, (u64, u32)>>> = Arc::new(Mutex::new(HashMap::new()));

    // --- OS-native watcher: push new/changed paths into `pending` ---
    let pending_for_events = Arc::clone(&pending);
    let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
        if let Ok(event) = res {
            for path in event.paths {
                if path.is_file() && is_supported_image(&path) && !is_temporary(&path) {
                    pending_for_events
                        .lock()
                        .unwrap()
                        .entry(path)
                        .or_insert((0, 0));
                }
            }
        }
    })
    .map_err(|e| format!("ファイル監視の初期化に失敗しました: {e}"))?;

    watcher
        .watch(&watch_dir, RecursiveMode::NonRecursive)
        .map_err(|e| format!("フォルダ監視の開始に失敗しました: {e}"))?;

    // --- worker thread: stability check, rescan, ingest ---
    let app_handle = app.clone();
    let dir_for_thread = watch_dir.clone();
    let stop_for_thread = Arc::clone(&stop_flag);
    let pending_for_thread = Arc::clone(&pending);

    std::thread::spawn(move || {
        let mut last_rescan = Instant::now() - Duration::from_secs(RESCAN_INTERVAL_SECS);
        loop {
            if stop_for_thread.load(Ordering::Relaxed) {
                break;
            }

            // Periodic rescan: catches files that existed before startup,
            // arrived during downtime, or were re-transferred after a
            // network interruption without generating an FS event we saw.
            if last_rescan.elapsed() >= Duration::from_secs(RESCAN_INTERVAL_SECS) {
                if let Ok(entries) = std::fs::read_dir(&dir_for_thread) {
                    let mut map = pending_for_thread.lock().unwrap();
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_file() && is_supported_image(&path) && !is_temporary(&path) {
                            let already_processed = {
                                let db = app_handle.state::<Db>();
                                let conn = db.0.lock().unwrap();
                                db::is_file_processed(&conn, &path.to_string_lossy())
                            };
                            if !already_processed {
                                map.entry(path).or_insert((0, 0));
                            }
                        }
                    }
                }
                last_rescan = Instant::now();
            }

            // Stability check for pending files.
            let candidates: Vec<PathBuf> = {
                let map = pending_for_thread.lock().unwrap();
                map.keys().cloned().collect()
            };

            for path in candidates {
                if stop_for_thread.load(Ordering::Relaxed) {
                    break;
                }
                let size = match std::fs::metadata(&path) {
                    Ok(m) => m.len(),
                    Err(_) => {
                        // vanished (moved away / deleted) -> forget it
                        pending_for_thread.lock().unwrap().remove(&path);
                        continue;
                    }
                };

                let ready = {
                    let mut map = pending_for_thread.lock().unwrap();
                    let entry = map.entry(path.clone()).or_insert((0, 0));
                    if entry.0 == size && size > 0 {
                        entry.1 += 1;
                    } else {
                        *entry = (size, 0);
                    }
                    if entry.1 >= STABLE_CHECKS {
                        map.remove(&path);
                        true
                    } else {
                        false
                    }
                };

                if ready {
                    let result = ingest::ingest_file(&app_handle, &path);
                    let event = match result {
                        Ok(ev) => ev,
                        Err(msg) => IngestEvent {
                            status: "error".into(),
                            source_path: path.to_string_lossy().into_owned(),
                            stored_path: None,
                            message: Some(msg),
                            session_image_count: 0,
                        },
                    };
                    let _ = app_handle.emit("image-ingested", &event);
                }
            }

            std::thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
        }
    });

    let state = app.state::<WatcherState>();
    *state.inner.lock().unwrap() = Some(WatcherHandle {
        watch_dir,
        stop_flag,
        _watcher: watcher,
    });

    let _ = app.emit("watcher-status", status(app));
    Ok(())
}

pub fn stop(app: &AppHandle) {
    let state = app.state::<WatcherState>();
    if let Some(handle) = state.inner.lock().unwrap().take() {
        handle.stop_flag.store(true, Ordering::Relaxed);
    }
    let _ = app.emit("watcher-status", status(app));
}

pub fn status(app: &AppHandle) -> WatcherStatus {
    let state = app.state::<WatcherState>();
    let guard = state.inner.lock().unwrap();
    match guard.as_ref() {
        Some(h) => WatcherStatus {
            active: true,
            watch_dir: Some(h.watch_dir.to_string_lossy().into_owned()),
        },
        None => WatcherStatus {
            active: false,
            watch_dir: None,
        },
    }
}
