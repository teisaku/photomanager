import { invoke } from "@tauri-apps/api/core";

export interface Patient {
  id: number;
  patient_id: string;
  name: string;
  name_kana: string | null;
  birth_date: string | null;
  note: string | null;
  created_at: string;
  updated_at: string;
}

export interface SessionInfo {
  active: boolean;
  session_uuid: string | null;
  patient_id: string | null;
  patient_name: string | null;
  started_at: string | null;
  image_count: number;
}

export interface WatcherStatus {
  active: boolean;
  watch_dir: string | null;
}

export interface AppSettings {
  watch_dir: string | null;
  storage_dir: string | null;
  delete_source_after_copy: boolean;
  session_auto_end_minutes: number;
  registered_user: string | null;
}

export interface ImageRecord {
  id: number;
  patient_id: string;
  patient_name: string;
  captured_at: string | null;
  treatment_date: string;
  category: string | null;
  original_filename: string;
  stored_path: string;
  file_hash: string;
  session_uuid: string;
  registered_by: string | null;
  registered_at: string;
  deleted_at: string | null;
  backup_status: string;
}

export interface IngestEvent {
  status: "registered" | "duplicate" | "no_session" | "error";
  source_path: string;
  stored_path: string | null;
  message: string | null;
  session_image_count: number;
}

export const api = {
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (s: {
    watchDir?: string | null;
    storageDir?: string | null;
    deleteSourceAfterCopy: boolean;
    sessionAutoEndMinutes: number;
    registeredUser?: string | null;
  }) =>
    invoke<AppSettings>("save_settings", {
      watchDir: s.watchDir ?? null,
      storageDir: s.storageDir ?? null,
      deleteSourceAfterCopy: s.deleteSourceAfterCopy,
      sessionAutoEndMinutes: s.sessionAutoEndMinutes,
      registeredUser: s.registeredUser ?? null,
    }),

  createPatient: (p: {
    patientId: string;
    name: string;
    nameKana?: string;
    birthDate?: string;
    note?: string;
  }) =>
    invoke<Patient>("create_patient", {
      patientId: p.patientId,
      name: p.name,
      nameKana: p.nameKana ?? null,
      birthDate: p.birthDate ?? null,
      note: p.note ?? null,
    }),
  searchPatients: (query: string) => invoke<Patient[]>("search_patients", { query }),

  startSession: (patientId: string) =>
    invoke<SessionInfo>("start_photo_session", { patientId }),
  endSession: () => invoke<SessionInfo>("end_photo_session"),
  getSessionInfo: () => invoke<SessionInfo>("get_session_info"),

  startWatching: () => invoke<WatcherStatus>("start_watching"),
  stopWatching: () => invoke<WatcherStatus>("stop_watching"),
  getWatcherStatus: () => invoke<WatcherStatus>("get_watcher_status"),

  listImages: (patientId?: string, sessionUuid?: string) =>
    invoke<ImageRecord[]>("list_images", {
      patientId: patientId ?? null,
      sessionUuid: sessionUuid ?? null,
    }),
  readImageBase64: (path: string) => invoke<string>("read_image_base64", { path }),
};
