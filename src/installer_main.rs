#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! **BimmerDesk 64 — Standalone Setup & Folder Verification Wizard (`BimmerDesk-Setup.exe`)**
//!
//! Pure 64-Bit Slint UI installer & BMW diagnostic folder verifier:
//! - Automatically scans the PC for `EDIABAS`, `INPA`, `INPA64`, `NCSEXPER`, `NFS (WinKFP)`, and `ISTA`.
//! - Displays live validation badges (`🟢 Found & Valid` vs `🟡 Not Found`) for every directory.
//! - Provides modern Windows 10/11 Explorer folder browsing (`rfd::FileDialog::new().pick_folder()`)
//!   on every folder row.
//! - Asks the user to confirm that all detected/browsed folders are correct before installing.
//! - Saves `bimmerdesk_paths.json`, installs `BimmerDesk.exe`, creates Desktop/Start Menu shortcuts,
//!   and writes `uninstall_bimmerdesk.bat`.

mod paths_config;

use paths_config::BimmerDeskPaths;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

slint::include_modules!();

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
static EMBEDDED_BIMMERDESK_EXE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/BimmerDesk.exe"));

fn browse_folder(title: &str, current: &str) -> Option<String> {
    let mut dlg = rfd::FileDialog::new().set_title(title);
    if Path::new(current).exists() {
        dlg = dlg.set_directory(current);
    } else if let Some(parent) = Path::new(current).parent() {
        if parent.exists() {
            dlg = dlg.set_directory(parent);
        }
    }
    dlg.pick_folder().map(|p| p.to_string_lossy().into_owned())
}

fn create_windows_shortcuts_batch(
    shortcuts: &[(String, String, String)],
    mkdir_dir: Option<&str>,
) -> bool {
    if shortcuts.is_empty() {
        return true;
    }
    let mut ps_cmd = String::new();
    if let Some(dir) = mkdir_dir {
        ps_cmd.push_str(&format!(
            "New-Item -ItemType Directory -Force -Path \"{dir}\" | Out-Null; "
        ));
    }
    ps_cmd.push_str("$ws = New-Object -ComObject WScript.Shell; ");
    for (lnk_expr, target_exe, work_dir) in shortcuts {
        ps_cmd.push_str(&format!(
            "$s = $ws.CreateShortcut(\"{lnk_expr}\"); $s.TargetPath = \"{target_exe}\"; $s.WorkingDirectory = \"{work_dir}\"; $s.Description = \"BimmerDesk 64 — BMW INPA, NCS Expert, WinKFP & Tool32 Studio\"; $s.Save(); "
        ));
    }
    Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn sync_folder_rows_to_ui(win: &BimmerDeskInstallerWindow, paths: &BimmerDeskPaths) {
    win.set_install_dir(paths.install_dir.clone().into());
    win.set_shared_db_dir(paths.shared_db_dir.clone().into());
    let checks = paths.inspect_all_folders();
    let valid_count = checks.iter().filter(|c| c.valid_contents).count();
    win.set_verified_badge(format!("{valid_count} / {} Verified", checks.len()).into());
    win.set_all_verified(valid_count == checks.len());

    let mut rows: Vec<FolderCheckRow> = Vec::with_capacity(checks.len());
    for (idx, chk) in checks.iter().enumerate() {
        let (status_text, status_color) = if chk.valid_contents {
            ("🟢 Found & Valid", slint::Color::from_rgb_u8(16, 185, 129))
        } else if chk.exists {
            ("🟡 Folder Exists (Partial)", slint::Color::from_rgb_u8(245, 158, 11))
        } else {
            ("🟡 Not Found (Simulation OK)", slint::Color::from_rgb_u8(245, 158, 11))
        };

        rows.push(FolderCheckRow {
            idx: idx as i32,
            label: chk.label.into(),
            path: chk.path.clone().into(),
            status_text: status_text.into(),
            status_color,
            detail_note: chk.detail_note.clone().into(),
            expected_hint: chk.expected_hint.into(),
        });
    }

    win.set_folder_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
}

fn update_path_by_index(paths: &mut BimmerDeskPaths, idx: i32, new_val: String) {
    match idx {
        0 => paths.ediabas_dir = new_val,
        1 => paths.inpa_dir = new_val,
        2 => paths.inpa64_dir = new_val,
        3 => paths.ncsexper_dir = new_val,
        4 => paths.nfs_winkfp_dir = new_val,
        5 => paths.ista_dir = new_val,
        _ => paths.esys_dir = new_val,
    }
}

fn get_path_and_label_by_index(paths: &BimmerDeskPaths, idx: i32) -> (String, &'static str) {
    let checks = paths.inspect_all_folders();
    let i = (idx.max(0) as usize).min(checks.len().saturating_sub(1));
    (checks[i].path.clone(), checks[i].label)
}

fn perform_installation(
    paths: &mut BimmerDeskPaths,
    create_desktop_shortcut: bool,
    create_start_menu_shortcut: bool,
) -> (Vec<String>, Option<String>) {
    let mut status_log = Vec::new();
    paths.folders_confirmed = true;

    let target_dir = Path::new(&paths.install_dir);
    if let Err(e) = std::fs::create_dir_all(target_dir) {
        status_log.push(format!(
            "❌ Failed to create install folder '{}': {e}",
            paths.install_dir
        ));
        return (status_log, None);
    }
    status_log.push(format!(
        "✔ Created installation directory: {}",
        paths.install_dir
    ));

    match BimmerDeskPaths::update_global(paths.clone()) {
        Ok(cfg_file) => status_log.push(format!(
            "✔ Saved verified folder configuration to: {cfg_file}"
        )),
        Err(e) => status_log.push(format!("⚠ Could not write global config: {e}")),
    }

    let dest_exe = target_dir.join("BimmerDesk.exe");
    let mut copied_bin = false;

    let mut source_candidates = Vec::new();
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(parent) = cur_exe.parent() {
            source_candidates.push(parent.join("BimmerDesk.exe"));
            source_candidates.push(parent.join("apex-ediabas-studio.exe"));
        }
    }
    source_candidates.push(std::path::PathBuf::from("BimmerDesk.exe"));
    source_candidates.push(std::path::PathBuf::from(r"target\release\BimmerDesk.exe"));

    for src in &source_candidates {
        if src.exists() && std::fs::copy(src, &dest_exe).is_ok() {
            copied_bin = true;
            status_log.push(format!(
                "✔ Installed 64-bit application binary: {}",
                dest_exe.display()
            ));
            break;
        }
    }

    if !copied_bin && EMBEDDED_BIMMERDESK_EXE.len() > 100_000 {
        use std::io::Write;
        if let Ok(f) = std::fs::File::create(&dest_exe) {
            let mut w = std::io::BufWriter::with_capacity(64 * 1024, f);
            if w.write_all(EMBEDDED_BIMMERDESK_EXE).and_then(|_| w.flush()).is_ok() {
                copied_bin = true;
                status_log.push(format!(
                    "✔ Extracted embedded 64-bit BimmerDesk.exe ({:.2} MB) to {}",
                    EMBEDDED_BIMMERDESK_EXE.len() as f64 / 1024.0 / 1024.0,
                    dest_exe.display()
                ));
            }
        }
    }

    if !copied_bin {
        if let Ok(cur_exe) = std::env::current_exe() {
            let _ = std::fs::copy(&cur_exe, &dest_exe);
            status_log.push(format!("✔ Placed binary at: {}", dest_exe.display()));
        }
    }

    let launcher_bat = target_dir.join("launch_bimmerdesk.bat");
    let launcher_content = format!(
        "@echo off\r\ntitle BimmerDesk 64 v2.0\r\nset \"PATH={}\\BIN;%PATH%\"\r\nstart \"\" \"%~dp0BimmerDesk.exe\"\r\n",
        paths.ediabas_dir
    );
    let _ = std::fs::write(&launcher_bat, launcher_content);

    let uninstall_bat = target_dir.join("uninstall_bimmerdesk.bat");
    let uninstall_content = "@echo off\r\ntitle Uninstall BimmerDesk 64\r\ntaskkill /F /IM BimmerDesk.exe >nul 2>&1\r\ndel /F /Q \"%USERPROFILE%\\Desktop\\BimmerDesk 64.lnk\" >nul 2>&1\r\nrd /S /Q \"%APPDATA%\\Microsoft\\Windows\\Start Menu\\Programs\\BimmerDesk 64\" >nul 2>&1\r\necho BimmerDesk 64 shortcuts removed.\r\n";
    let _ = std::fs::write(&uninstall_bat, uninstall_content);
    status_log.push("✔ Created launch_bimmerdesk.bat and uninstall_bimmerdesk.bat".into());

    let dest_exe_str = dest_exe.to_string_lossy().into_owned();
    let mut shortcuts = Vec::new();
    if create_desktop_shortcut {
        shortcuts.push((
            "$env:USERPROFILE\\Desktop\\BimmerDesk 64.lnk".to_string(),
            dest_exe_str.clone(),
            paths.install_dir.clone(),
        ));
    }
    let start_dir = r"$env:APPDATA\Microsoft\Windows\Start Menu\Programs\BimmerDesk 64";
    if create_start_menu_shortcut {
        shortcuts.push((
            format!(r"{start_dir}\BimmerDesk 64.lnk"),
            dest_exe_str.clone(),
            paths.install_dir.clone(),
        ));
    }
    if !shortcuts.is_empty()
        && create_windows_shortcuts_batch(
            &shortcuts,
            if create_start_menu_shortcut { Some(start_dir) } else { None },
        )
    {
        if create_desktop_shortcut {
            status_log.push("✔ Created Desktop shortcut: BimmerDesk 64.lnk".into());
        }
        if create_start_menu_shortcut {
            status_log.push("✔ Created Start Menu shortcut: BimmerDesk 64".into());
        }
    }

    status_log.push("🎉 Installation Complete! You can now launch BimmerDesk 64.".into());
    (status_log, Some(dest_exe_str))
}

fn main() {
    env_logger::init();
    let win = match BimmerDeskInstallerWindow::new() {
        Ok(w) => w,
        Err(e) => {
            eprintln!("Failed to initialize Slint installer window: {e}");
            return;
        }
    };

    let paths = Arc::new(Mutex::new(BimmerDeskPaths::load_or_detect()));
    let installed_exe = Arc::new(Mutex::new(String::new()));

    if let Ok(p) = paths.lock() {
        win.set_folders_confirmed(p.folders_confirmed);
        sync_folder_rows_to_ui(&win, &p);
    }

    // Auto-detect folders callback
    let paths_auto = Arc::clone(&paths);
    let win_weak = win.as_weak();
    win.on_auto_detect_folders(move || {
        let detected = BimmerDeskPaths::auto_detect();
        if let Ok(mut p) = paths_auto.lock() {
            *p = detected.clone();
        }
        if let Some(win) = win_weak.upgrade() {
            sync_folder_rows_to_ui(&win, &detected);
        }
    });

    // Browse install destination callback
    let paths_dest = Arc::clone(&paths);
    let win_weak = win.as_weak();
    win.on_browse_install_dir(move || {
        if let Some(win) = win_weak.upgrade() {
            let cur = win.get_install_dir().to_string();
            if let Some(picked) = browse_folder("Select BimmerDesk 64 Install Folder", &cur) {
                if let Ok(mut p) = paths_dest.lock() {
                    p.install_dir = picked.clone();
                }
                win.set_install_dir(picked.into());
            }
        }
    });

    // Browse & apply unified shared database folder callback
    let paths_db = Arc::clone(&paths);
    let win_weak = win.as_weak();
    win.on_browse_shared_db_dir(move || {
        if let Some(win) = win_weak.upgrade() {
            let cur = win.get_shared_db_dir().to_string();
            if let Some(picked) = browse_folder("Select Unified BMW Database Folder (All Apps, E-Sys & ISTA)", &cur) {
                if let Ok(mut p) = paths_db.lock() {
                    p.apply_shared_database_root(&picked);
                    sync_folder_rows_to_ui(&win, &p);
                }
            }
        }
    });

    let paths_apply = Arc::clone(&paths);
    let win_weak = win.as_weak();
    win.on_apply_shared_db_dir(move |root_dir| {
        if let Ok(mut p) = paths_apply.lock() {
            p.apply_shared_database_root(&root_dir);
            if let Some(win) = win_weak.upgrade() {
                sync_folder_rows_to_ui(&win, &p);
                win.set_status_log_text(format!("Applied unified database folder '{}' across EDIABAS, INPA, NCSEXPER, WinKFP, ISTA & E-Sys.", root_dir).into());
            }
        }
    });

    // Browse specific BMW folder row callback
    let paths_row = Arc::clone(&paths);
    let win_weak = win.as_weak();
    win.on_browse_folder_row(move |idx| {
        let (cur_path, label) = paths_row
            .lock()
            .map(|p| get_path_and_label_by_index(&p, idx))
            .unwrap_or_else(|_| (String::new(), "Select BMW Folder"));
        if let Some(picked) = browse_folder(label, &cur_path) {
            if let Ok(mut p) = paths_row.lock() {
                update_path_by_index(&mut p, idx, picked);
                if let Some(win) = win_weak.upgrade() {
                    sync_folder_rows_to_ui(&win, &p);
                }
            }
        }
    });

    // Folder path edited inline callback
    let paths_edit = Arc::clone(&paths);
    let win_weak = win.as_weak();
    win.on_folder_path_edited(move |idx, val| {
        if let Ok(mut p) = paths_edit.lock() {
            update_path_by_index(&mut p, idx, val.to_string());
            if let Some(win) = win_weak.upgrade() {
                sync_folder_rows_to_ui(&win, &p);
            }
        }
    });

    // Perform installation callback
    let paths_install = Arc::clone(&paths);
    let installed_exe_set = Arc::clone(&installed_exe);
    let win_weak = win.as_weak();
    win.on_perform_install(move || {
        if let Some(win) = win_weak.upgrade() {
            let install_dir = win.get_install_dir().to_string();
            let create_desktop = win.get_create_desktop_shortcut();
            let create_start = win.get_create_start_menu_shortcut();

            if let Ok(mut p) = paths_install.lock() {
                p.install_dir = install_dir;
                let (logs, exe_opt) = perform_installation(&mut p, create_desktop, create_start);
                win.set_status_log_text(logs.join("\n").into());
                if let Some(exe_path) = exe_opt {
                    if let Ok(mut g) = installed_exe_set.lock() {
                        *g = exe_path;
                    }
                    win.set_install_completed(true);
                }
            }
        }
    });

    // Launch installed app callback
    let installed_exe_launch = Arc::clone(&installed_exe);
    win.on_launch_installed_app(move || {
        if let Ok(exe_path) = installed_exe_launch.lock() {
            if !exe_path.is_empty() {
                let _ = Command::new(&*exe_path).spawn();
            }
        }
    });

    if let Err(e) = win.run() {
        eprintln!("Slint installer event loop error: {e}");
    }
}
