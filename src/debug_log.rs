//! Thread-safe debug audit logging system for BimmerDesk 64.
//!
//! Strict requirement: ZERO external disk log files written when disabled.
//! When enabled via the About modal, records UI events, button clicks, tab navigation,
//! and complete EDIABAS api64 job dispatches (SGBD, Job, parameters, results, and errors).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::SystemTime;

static DEBUG_LOGGING_ACTIVE: AtomicBool = AtomicBool::new(false);
static LOG_MUTEX: Mutex<()> = Mutex::new(());

/// Returns true if verbose debug audit logging is currently enabled.
pub fn is_debug_logging() -> bool {
    DEBUG_LOGGING_ACTIVE.load(Ordering::Relaxed)
}

/// Toggles debug audit logging and saves the state to persistent user preferences.
pub fn set_debug_logging(enabled: bool) {
    DEBUG_LOGGING_ACTIVE.store(enabled, Ordering::Relaxed);
    save_debug_preference(enabled);
    if enabled {
        log_event("SYSTEM", "Verbose diagnostic & UI debug logging enabled by user");
    }
}

/// Initializes debug logging state from user preferences on application startup.
pub fn init_debug_logging() {
    let enabled = load_debug_preference();
    DEBUG_LOGGING_ACTIVE.store(enabled, Ordering::Relaxed);
}

/// Resolves the canonical destination path for the debug audit log file.
pub fn get_log_file_path() -> PathBuf {
    let ediabas_log = Path::new(r"C:\EDIABAS\LOG");
    if ediabas_log.exists() && ediabas_log.is_dir() {
        return ediabas_log.join("bimmerdesk_debug.log");
    }

    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("BimmerDesk64");
        let _ = std::fs::create_dir_all(&dir);
        return dir.join("bimmerdesk_debug.log");
    }

    PathBuf::from("bimmerdesk_debug.log")
}

/// Returns current size of the debug log in bytes, or 0 if it doesn't exist.
pub fn get_log_size_bytes() -> u64 {
    let p = get_log_file_path();
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// Clears the debug audit log file.
pub fn clear_log() {
    let p = get_log_file_path();
    if p.exists() {
        let _ = File::create(&p);
    }
}

/// Opens the log file in Windows Notepad or default editor.
pub fn open_log_file() {
    let p = get_log_file_path();
    if !p.exists() {
        let _ = File::create(&p);
    }
    let _ = std::process::Command::new("notepad.exe").arg(&p).spawn();
}

/// Records a timestamped audit event if debug logging is enabled.
/// If disabled, this is an immediate no-op (zero I/O, no file writes).
pub fn log_event(category: &str, message: &str) {
    if !DEBUG_LOGGING_ACTIVE.load(Ordering::Relaxed) {
        return;
    }

    let _guard = match LOG_MUTEX.lock() {
        Ok(g) => g,
        Err(_) => return,
    };

    let log_path = get_log_file_path();
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let timestamp = format_current_timestamp();
    let line = format!("[{timestamp}] [{category}] {message}\n");

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn format_current_timestamp() -> String {
    let now = SystemTime::now();
    let dur = now.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let secs = dur.as_secs();
    let millis = dur.subsec_millis();

    let sec_in_day = secs % 86400;
    let hours = (sec_in_day / 3600) % 24;
    let minutes = (sec_in_day % 3600) / 60;
    let seconds = sec_in_day % 60;

    let days = secs / 86400;
    let year = 1970 + (days * 400 / 146097);
    format!("{year:04}-{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

fn get_pref_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        let dir = PathBuf::from(appdata).join("BimmerDesk64");
        let _ = std::fs::create_dir_all(&dir);
        dir.join("debug_pref.ini")
    })
}

fn load_debug_preference() -> bool {
    if let Some(path) = get_pref_path() {
        if let Ok(content) = std::fs::read_to_string(path) {
            return content.trim() == "1" || content.trim().eq_ignore_ascii_case("true");
        }
    }
    false
}

fn save_debug_preference(enabled: bool) {
    if let Some(path) = get_pref_path() {
        let _ = std::fs::write(path, if enabled { "1" } else { "0" });
    }
}

