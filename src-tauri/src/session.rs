//! Photo session state.
//!
//! Exactly one session may be active at a time. Images received while a
//! session is active are auto-registered to that session's patient.
//! An optional inactivity timer auto-ends the session.

use serde::Serialize;
use std::sync::Mutex;
use std::time::Instant;

#[derive(Default)]
pub struct SessionState {
    pub inner: Mutex<Option<ActiveSession>>,
}

pub struct ActiveSession {
    pub session_uuid: String,
    pub patient_id: String,
    pub patient_name: String,
    pub started_at: String,
    pub last_activity: Instant,
}

impl ActiveSession {
    pub fn touch(&mut self) {
        self.last_activity = Instant::now();
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub active: bool,
    pub session_uuid: Option<String>,
    pub patient_id: Option<String>,
    pub patient_name: Option<String>,
    pub started_at: Option<String>,
    pub image_count: i64,
}

impl SessionInfo {
    pub fn inactive() -> Self {
        SessionInfo {
            active: false,
            session_uuid: None,
            patient_id: None,
            patient_name: None,
            started_at: None,
            image_count: 0,
        }
    }
}
