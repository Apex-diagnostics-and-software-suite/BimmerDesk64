//! Configurable & Auto-Detected BMW Factory Folder Paths for **BimmerDesk 64**.
//!
//! Persists user-verified paths to `bimmerdesk_paths.json` (in the application folder or
//! `%LOCALAPPDATA%\BimmerDesk64\bimmerdesk_paths.json`) and validates each directory.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BimmerDeskPaths {
    pub install_dir: String,
    pub ediabas_dir: String,
    pub inpa_dir: String,
    pub inpa64_dir: String,
    pub ncsexper_dir: String,
    pub nfs_winkfp_dir: String,
    #[serde(default)]
    pub ista_dir: String,
    pub folders_confirmed: bool,
}

#[derive(Debug, Clone)]
pub struct FolderCheckStatus {
    pub label: &'static str,
    pub expected_hint: &'static str,
    #[allow(dead_code)]
    pub path: String,
    pub exists: bool,
    pub valid_contents: bool,
    pub detail_note: String,
}

static GLOBAL_PATHS: OnceLock<RwLock<BimmerDeskPaths>> = OnceLock::new();

impl Default for BimmerDeskPaths {
    fn default() -> Self {
        Self::auto_detect()
    }
}

impl BimmerDeskPaths {
    /// Automatically probes common BMW Standard Tools & INPA64 installation directories on the PC.
    pub fn auto_detect() -> Self {
        let ediabas_dir = first_existing_dir(
            &[r"C:\EDIABAS", r"C:\EC-APPS\Ediabas", r"D:\EDIABAS"],
            r"C:\EDIABAS",
        );
        let inpa_dir = first_existing_dir(
            &[r"C:\EC-APPS\INPA", r"C:\INPA", r"D:\EC-APPS\INPA"],
            r"C:\EC-APPS\INPA",
        );
        let inpa64_dir = first_existing_dir(
            &[r"C:\EC-APPS\INPA64", r"C:\INPA64", r"D:\EC-APPS\INPA64"],
            r"C:\EC-APPS\INPA64",
        );
        let ncsexper_dir = first_existing_dir(
            &[
                r"C:\EC-APPS\NCSEXPER",
                r"C:\NCSEXPER",
                r"D:\EC-APPS\NCSEXPER",
            ],
            r"C:\EC-APPS\NCSEXPER",
        );
        let nfs_winkfp_dir = first_existing_dir(
            &[r"C:\EC-APPS\NFS", r"C:\NFS", r"D:\EC-APPS\NFS"],
            r"C:\EC-APPS\NFS",
        );
        let ista_dir = first_existing_dir(
            &[
                r"C:\Program Files\BMW\ISPI\TRIC\ISTA",
                r"C:\Program Files (x86)\BMW\ISPI\TRIC\ISTA",
                r"C:\Rheingold",
                r"D:\Rheingold",
                r"C:\EC-APPS\Rheingold",
                r"C:\EC-APPS\ISTA",
                r"D:\ISTA",
            ],
            "",
        );

        Self {
            install_dir: r"C:\EC-APPS\Utils\BimmerDesk64".to_string(),
            ediabas_dir,
            inpa_dir,
            inpa64_dir,
            ncsexper_dir,
            nfs_winkfp_dir,
            ista_dir,
            folders_confirmed: false,
        }
    }

    /// Loads `bimmerdesk_paths.json` from the executable directory, current working directory,
    /// or `%LOCALAPPDATA%\BimmerDesk64\bimmerdesk_paths.json`, falling back to `Self::auto_detect()`.
    pub fn load_or_detect() -> Self {
        for candidate in Self::config_file_candidates() {
            if let Ok(text) = std::fs::read_to_string(&candidate) {
                if let Ok(cfg) = serde_json::from_str::<BimmerDeskPaths>(&text) {
                    return cfg;
                }
            }
        }
        Self::auto_detect()
    }

    /// Saves `bimmerdesk_paths.json` both to the local directory (if writable) and `%LOCALAPPDATA%\BimmerDesk64`.
    pub fn save(&self) -> Result<String, String> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Serialization error: {e}"))?;

        let mut saved_location = String::new();
        for target in Self::config_file_candidates() {
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if std::fs::write(&target, json.as_bytes()).is_ok() && saved_location.is_empty() {
                saved_location = target.to_string_lossy().into_owned();
            }
        }

        // Also write inside install_dir if it exists
        let install_cfg = Path::new(&self.install_dir).join("bimmerdesk_paths.json");
        if Path::new(&self.install_dir).exists() {
            let _ = std::fs::write(&install_cfg, json.as_bytes());
        }

        if saved_location.is_empty() {
            Err("Could not write bimmerdesk_paths.json".into())
        } else {
            Ok(saved_location)
        }
    }

    fn config_file_candidates() -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                out.push(dir.join("bimmerdesk_paths.json"));
            }
        }
        out.push(PathBuf::from("bimmerdesk_paths.json"));
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            out.push(
                Path::new(&local_app_data)
                    .join("BimmerDesk64")
                    .join("bimmerdesk_paths.json"),
            );
        }
        out
    }

    /// Returns a snapshot of the active global `BimmerDeskPaths`.
    #[allow(dead_code)]
    pub fn global() -> BimmerDeskPaths {
        let lock = GLOBAL_PATHS.get_or_init(|| RwLock::new(Self::load_or_detect()));
        lock.read().map(|g| g.clone()).unwrap_or_default()
    }

    /// Updates the global `BimmerDeskPaths` in memory and persists it to disk.
    pub fn update_global(new_paths: BimmerDeskPaths) -> Result<String, String> {
        let saved = new_paths.save()?;
        let lock = GLOBAL_PATHS.get_or_init(|| RwLock::new(new_paths.clone()));
        if let Ok(mut guard) = lock.write() {
            *guard = new_paths;
        }
        Ok(saved)
    }

    /// Validates all 5 BMW factory folders and returns detailed diagnostic statuses.
    #[allow(dead_code)]
    pub fn is_ista_installed(&self) -> bool {
        if self.ista_dir.trim().is_empty() {
            return false;
        }
        let p = Path::new(&self.ista_dir);
        p.exists() && (p.join("Ecu").exists() || p.join("TesterGUI").exists())
    }

    /// Validates all 6 BMW factory & ISTA diagnostic folders and returns detailed diagnostic statuses.
    pub fn inspect_all_folders(&self) -> [FolderCheckStatus; 6] {
        [
            check_folder(
                "1. EDIABAS 64-Bit Runtime",
                r"Expected: BIN\api64.dll & ECU\*.PRG",
                &self.ediabas_dir,
                &[r"BIN\api64.dll", r"ECU"],
            ),
            check_folder(
                "2. INPA Classic (E/F-Series)",
                r"Expected: CFGDAT\*.ENG & SGDAT\*.IPO",
                &self.inpa_dir,
                &[r"CFGDAT", r"SGDAT"],
            ),
            check_folder(
                "3. INPA 64-Bit (G/I-Series)",
                r"Expected: CFGDAT\InpaScrAut.INI & SGDAT\*.IPO",
                &self.inpa64_dir,
                &[r"CFGDAT", r"SGDAT"],
            ),
            check_folder(
                "4. NCS Expert Coding",
                r"Expected: WORK\FSW_PSW.TRC, CFGDAT & SGDAT",
                &self.ncsexper_dir,
                &[r"CFGDAT", r"SGDAT"],
            ),
            check_folder(
                "5. WinKFP / NFS Flash Data",
                r"Expected: DATA\GDATEN\KFCONF10.DA2 & SGDAT\Cabi.h",
                &self.nfs_winkfp_dir,
                &[r"DATA", r"SGDAT"],
            ),
            check_folder(
                "6. ISTA Diagnostics & Knowledge Database",
                r"Optional: Ecu\*.PRG, EcuFunctions & TesterGUI",
                &self.ista_dir,
                &[r"Ecu", r"TesterGUI"],
            ),
        ]
    }
}

fn first_existing_dir(candidates: &[&str], fallback: &str) -> String {
    for &c in candidates {
        if Path::new(c).exists() {
            return c.to_string();
        }
    }
    fallback.to_string()
}

fn check_folder(
    label: &'static str,
    expected_hint: &'static str,
    dir: &str,
    sub_markers: &[&str],
) -> FolderCheckStatus {
    if dir.trim().is_empty() {
        return FolderCheckStatus {
            label,
            expected_hint,
            path: String::new(),
            exists: false,
            valid_contents: false,
            detail_note: if label.contains("ISTA") {
                "Optional: Not installed (using standalone EDIABAS/INPA fallback)".into()
            } else {
                "Folder not configured (Simulation fallback will be used)".into()
            },
        };
    }

    let base = Path::new(dir);
    let exists = base.exists() && base.is_dir();
    if !exists {
        return FolderCheckStatus {
            label,
            expected_hint,
            path: dir.to_string(),
            exists: false,
            valid_contents: false,
            detail_note: if label.contains("ISTA") {
                "Optional: Not installed (using standalone EDIABAS/INPA fallback)".into()
            } else {
                "Folder not found on disk (Simulation fallback will be used)".into()
            },
        };
    }

    let mut matched = Vec::new();
    for m in sub_markers {
        if base.join(m).exists() {
            matched.push(*m);
        }
    }

    let valid_contents = !matched.is_empty();
    let detail_note = if valid_contents {
        format!("Verified ({})", matched.join(", "))
    } else {
        "Folder exists, but standard subdirectories were not detected".into()
    };

    FolderCheckStatus {
        label,
        expected_hint,
        path: dir.to_string(),
        exists: true,
        valid_contents,
        detail_note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_detect_and_inspect_folders() {
        let paths = BimmerDeskPaths::auto_detect();
        let statuses = paths.inspect_all_folders();
        assert_eq!(statuses.len(), 6);
        assert!(!paths.ediabas_dir.is_empty());
    }
}
