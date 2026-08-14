mod commands;
pub mod db;
pub mod ingest;
pub mod session;
pub mod watcher;

use db::Db;
use session::SessionState;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{Emitter, Manager};
use watcher::WatcherState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::init();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            // App data dir: e.g.
            //   macOS:   ~/Library/Application Support/com.dental.photo-manager/
            //   Windows: %APPDATA%\com.dental.photo-manager\
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data dir");
            std::fs::create_dir_all(&data_dir)?;
            let db_path = data_dir.join("dental_photos.sqlite3");
            let conn = db::open(&db_path)?;

            app.manage(Db(Mutex::new(conn)));
            app.manage(SessionState::default());
            app.manage(WatcherState::default());

            // Auto-resume watching if a watch dir was configured previously.
            {
                let handle = app.handle().clone();
                let watch_dir = {
                    let db = handle.state::<Db>();
                    let conn = db.0.lock().unwrap();
                    db::get_setting(&conn, "watch_dir")
                };
                if let Some(dir) = watch_dir {
                    if let Err(e) = watcher::start(&handle, dir.clone().into()) {
                        log::warn!("起動時の監視再開に失敗: {e}");
                    }
                }
            }

            // Inactivity auto-end timer for photo sessions.
            {
                let handle = app.handle().clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(Duration::from_secs(30));
                    let minutes = {
                        let db = handle.state::<Db>();
                        let conn = db.0.lock().unwrap();
                        db::load_settings(&conn).session_auto_end_minutes
                    };
                    if minutes <= 0 {
                        continue;
                    }
                    let expired_uuid = {
                        let state = handle.state::<SessionState>();
                        let mut guard = state.inner.lock().unwrap();
                        match guard.as_ref() {
                            Some(s)
                                if s.last_activity.elapsed()
                                    >= Duration::from_secs(minutes as u64 * 60) =>
                            {
                                guard.take().map(|s| s.session_uuid)
                            }
                            _ => None,
                        }
                    };
                    if let Some(uuid) = expired_uuid {
                        {
                            let db = handle.state::<Db>();
                            let conn = db.0.lock().unwrap();
                            let _ = db::end_session(&conn, &uuid);
                        }
                        let _ = handle.emit("session-changed", session::SessionInfo::inactive());
                        let _ = handle.emit("session-auto-ended", &uuid);
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::create_patient,
            commands::search_patients,
            commands::update_patient,
            commands::start_photo_session,
            commands::end_photo_session,
            commands::get_session_info,
            commands::start_watching,
            commands::stop_watching,
            commands::get_watcher_status,
            commands::list_images,
            commands::read_image_base64,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
