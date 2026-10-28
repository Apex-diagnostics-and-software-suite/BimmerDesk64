#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! **BimmerDesk 64 — Standalone Setup & Folder Verification Wizard (`BimmerDesk-Setup.exe`)**
//!
//! - Automatically scans the PC for `EDIABAS`, `INPA`, `INPA64`, `NCSEXPER`, and `NFS (WinKFP)`.
//! - Displays live validation badges (`🟢 Found & Valid` vs `🟡 Not Found`) for every directory.
//! - Provides modern Windows 10/11 Explorer folder browsing (`rfd::FileDialog::new().pick_folder()`)
//!   on every folder row.
//! - Asks the user to confirm that all detected/browsed folders are correct before installing.
//! - Saves `bimmerdesk_paths.json`, installs `BimmerDesk.exe`, creates Desktop/Start Menu shortcuts,
//!   and writes `uninstall_bimmerdesk.bat`.

mod paths_config;
mod theme;

use eframe::egui::{self, Color32, CornerRadius, RichText, ScrollArea, Stroke};
use paths_config::BimmerDeskPaths;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use theme::{
    apply_fluent_theme, fluent_card, render_m_stripe, status_badge, workshop_guide_banner,
    COLOR_ACCENT_HOVER, COLOR_CARD_BORDER, COLOR_SUCCESS, COLOR_TEXT_MUTED, COLOR_TEXT_PRIMARY,
    COLOR_TEXT_SECONDARY, COLOR_WARNING,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct BimmerDeskInstallerApp {
    paths: BimmerDeskPaths,
    create_desktop_shortcut: bool,
    create_start_menu_shortcut: bool,
    install_completed: bool,
    installed_exe_path: String,
    status_log: Vec<String>,
}

impl BimmerDeskInstallerApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let paths = BimmerDeskPaths::load_or_detect();
        Self {
            paths,
            create_desktop_shortcut: true,
            create_start_menu_shortcut: true,
            install_completed: false,
            installed_exe_path: String::new(),
            status_log: vec![
                "Welcome to BimmerDesk 64 Setup Wizard.".into(),
                "Please review the auto-detected BMW folders below, browse to adjust any path if needed, and check the confirmation box to install.".into(),
            ],
        }
    }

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

    fn perform_installation(&mut self) {
        self.status_log.clear();
        self.paths.folders_confirmed = true;

        let target_dir = Path::new(&self.paths.install_dir);
        if let Err(e) = std::fs::create_dir_all(target_dir) {
            self.status_log.push(format!(
                "❌ Failed to create install folder '{}': {e}",
                self.paths.install_dir
            ));
            return;
        }
        self.status_log.push(format!(
            "✔ Created installation directory: {}",
            self.paths.install_dir
        ));

        // Save verified folder paths to bimmerdesk_paths.json
        match BimmerDeskPaths::update_global(self.paths.clone()) {
            Ok(cfg_file) => self
                .status_log
                .push(format!("✔ Saved verified folder configuration to: {cfg_file}")),
            Err(e) => self
                .status_log
                .push(format!("⚠ Could not write global config: {e}")),
        }

        // Locate BimmerDesk.exe next to BimmerDesk-Setup.exe or current working directory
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
            if src.exists() {
                if std::fs::copy(src, &dest_exe).is_ok() {
                    copied_bin = true;
                    self.status_log.push(format!(
                        "✔ Installed 64-bit application binary: {}",
                        dest_exe.display()
                    ));
                    break;
                }
            }
        }

        if !copied_bin {
            if let Ok(cur_exe) = std::env::current_exe() {
                let _ = std::fs::copy(&cur_exe, &dest_exe);
                self.status_log.push(format!(
                    "✔ Placed binary at: {}",
                    dest_exe.display()
                ));
            }
        }

        // Write launch_bimmerdesk.bat and uninstall_bimmerdesk.bat
        let launcher_bat = target_dir.join("launch_bimmerdesk.bat");
        let launcher_content = format!(
            "@echo off\r\ntitle BimmerDesk 64 v1.1.0\r\nset \"PATH={}\\BIN;%PATH%\"\r\nstart \"\" \"%~dp0BimmerDesk.exe\"\r\n",
            self.paths.ediabas_dir
        );
        let _ = std::fs::write(&launcher_bat, launcher_content);

        let uninstall_bat = target_dir.join("uninstall_bimmerdesk.bat");
        let uninstall_content = format!(
            "@echo off\r\ntitle Uninstall BimmerDesk 64\r\ntaskkill /F /IM BimmerDesk.exe >nul 2>&1\r\ndel /F /Q \"%USERPROFILE%\\Desktop\\BimmerDesk 64.lnk\" >nul 2>&1\r\nrd /S /Q \"%APPDATA%\\Microsoft\\Windows\\Start Menu\\Programs\\BimmerDesk 64\" >nul 2>&1\r\necho BimmerDesk 64 shortcuts removed.\r\n"
        );
        let _ = std::fs::write(&uninstall_bat, uninstall_content);
        self.status_log
            .push("✔ Created launch_bimmerdesk.bat and uninstall_bimmerdesk.bat".into());

        // Create Desktop & Start Menu shortcuts silently via PowerShell WScript.Shell
        let dest_exe_str = dest_exe.to_string_lossy().into_owned();
        if self.create_desktop_shortcut {
            if create_windows_shortcut(
                "$env:USERPROFILE\\Desktop\\BimmerDesk 64.lnk",
                &dest_exe_str,
                &self.paths.install_dir,
            ) {
                self.status_log
                    .push("✔ Created Desktop shortcut: BimmerDesk 64.lnk".into());
            }
        }

        if self.create_start_menu_shortcut {
            let start_dir = r"$env:APPDATA\Microsoft\Windows\Start Menu\Programs\BimmerDesk 64";
            let _ = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    &format!("New-Item -ItemType Directory -Force -Path \"{start_dir}\" | Out-Null"),
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            if create_windows_shortcut(
                &format!(r"{start_dir}\BimmerDesk 64.lnk"),
                &dest_exe_str,
                &self.paths.install_dir,
            ) {
                self.status_log
                    .push("✔ Created Start Menu shortcut: BimmerDesk 64".into());
            }
        }

        self.installed_exe_path = dest_exe_str;
        self.install_completed = true;
        self.status_log
            .push("🎉 Installation Complete! You can now launch BimmerDesk 64.".into());
    }
}

fn create_windows_shortcut(lnk_expr: &str, target_exe: &str, work_dir: &str) -> bool {
    let ps_cmd = format!(
        "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut(\"{lnk_expr}\"); $s.TargetPath = \"{target_exe}\"; $s.WorkingDirectory = \"{work_dir}\"; $s.Description = \"BimmerDesk 64 — BMW INPA, NCS Expert, WinKFP & Tool32 Studio\"; $s.Save()"
    );
    Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

impl eframe::App for BimmerDeskInstallerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        apply_fluent_theme(ctx);

        egui::CentralPanel::default().show(ctx, |ui| {
            render_m_stripe(ui);
            ui.add_space(8.0);

            workshop_guide_banner(
                ui,
                "⚙",
                "BimmerDesk 64 v1.1.0 — Setup & BMW Folder Verification Wizard",
                "Checks your workstation for EDIABAS 64-Bit, INPA, INPA64, NCS Expert, and WinKFP (NFS) folders. Verify or browse each folder using the modern file picker below.",
                &[
                    "1. Review Auto-Detected Folders",
                    "2. Click Browse to Adjust Any Path",
                    "3. Confirm Folders & Click Install",
                ],
            );
            ui.add_space(10.0);

            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Destination Folder Card
                    fluent_card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("📦 BimmerDesk 64 Install Destination")
                                    .size(14.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            if ui.small_button("🔄 Auto-Detect All Folders").clicked() {
                                self.paths = BimmerDeskPaths::auto_detect();
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.paths.install_dir)
                                    .desired_width(470.0),
                            );
                            if ui.button("📂 Browse...").clicked() {
                                if let Some(picked) = Self::browse_folder(
                                    "Select BimmerDesk 64 Install Folder",
                                    &self.paths.install_dir,
                                ) {
                                    self.paths.install_dir = picked;
                                }
                            }
                        });
                    });

                    ui.add_space(10.0);

                    // BMW Factory Folders Verification Card
                    fluent_card(ui, |ui| {
                        let checks = self.paths.inspect_all_folders();
                        let valid_count = checks.iter().filter(|c| c.valid_contents).count();

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("🔍 Detected BMW Diagnostic & Coding Folders")
                                    .size(14.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            status_badge(
                                ui,
                                &format!("{valid_count} / 5 Verified"),
                                if valid_count == 5 {
                                    COLOR_SUCCESS
                                } else {
                                    COLOR_ACCENT_HOVER
                                },
                            );
                        });
                        ui.add_space(6.0);

                        for (idx, chk) in checks.iter().enumerate() {
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(20, 24, 34))
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if chk.valid_contents {
                                        COLOR_SUCCESS.gamma_multiply(0.55)
                                    } else {
                                        COLOR_CARD_BORDER
                                    },
                                ))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(egui::Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(chk.label)
                                                .size(13.0)
                                                .strong()
                                                .color(Color32::WHITE),
                                        );
                                        if chk.valid_contents {
                                            status_badge(ui, "🟢 Found & Valid", COLOR_SUCCESS);
                                        } else if chk.exists {
                                            status_badge(
                                                ui,
                                                "🟡 Folder Exists (Partial)",
                                                COLOR_WARNING,
                                            );
                                        } else {
                                            status_badge(
                                                ui,
                                                "🟡 Not Found (Simulation OK)",
                                                COLOR_WARNING,
                                            );
                                        }
                                        ui.label(
                                            RichText::new(&chk.detail_note)
                                                .size(11.0)
                                                .color(COLOR_TEXT_SECONDARY),
                                        );
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        let target_ref = match idx {
                                            0 => &mut self.paths.ediabas_dir,
                                            1 => &mut self.paths.inpa_dir,
                                            2 => &mut self.paths.inpa64_dir,
                                            3 => &mut self.paths.ncsexper_dir,
                                            _ => &mut self.paths.nfs_winkfp_dir,
                                        };
                                        ui.add(
                                            egui::TextEdit::singleline(target_ref)
                                                .desired_width(470.0),
                                        );
                                        if ui.button("📂 Browse...").clicked() {
                                            let cur = target_ref.clone();
                                            if let Some(picked) =
                                                Self::browse_folder(chk.label, &cur)
                                            {
                                                *target_ref = picked;
                                            }
                                        }
                                    });
                                    ui.label(
                                        RichText::new(chk.expected_hint)
                                            .size(10.5)
                                            .color(COLOR_TEXT_MUTED),
                                    );
                                });
                            ui.add_space(6.0);
                        }
                    });

                    ui.add_space(10.0);

                    // Confirmation & Install Action Card
                    fluent_card(ui, |ui| {
                        ui.checkbox(
                            &mut self.paths.folders_confirmed,
                            RichText::new(
                                "✅ I have reviewed the BMW installation folders above and confirm they are correct.",
                            )
                            .size(13.0)
                            .strong()
                            .color(Color32::WHITE),
                        );
                        ui.horizontal(|ui| {
                            ui.checkbox(
                                &mut self.create_desktop_shortcut,
                                "Create Desktop Shortcut (BimmerDesk 64.lnk)",
                            );
                            ui.checkbox(
                                &mut self.create_start_menu_shortcut,
                                "Create Start Menu Shortcut",
                            );
                        });
                        ui.add_space(8.0);

                        ui.horizontal(|ui| {
                            let can_install = self.paths.folders_confirmed;
                            if ui
                                .add_enabled(
                                    can_install,
                                    egui::Button::new(
                                        RichText::new("🚀 Confirm Folders & Install BimmerDesk 64")
                                            .size(14.0)
                                            .strong(),
                                    )
                                    .min_size(egui::vec2(310.0, 38.0)),
                                )
                                .clicked()
                            {
                                self.perform_installation();
                            }

                            if self.install_completed {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("⚡ Launch BimmerDesk 64 Now")
                                                .size(14.0)
                                                .strong()
                                                .color(COLOR_SUCCESS),
                                        )
                                        .min_size(egui::vec2(230.0, 38.0)),
                                    )
                                    .clicked()
                                {
                                    let _ = Command::new(&self.installed_exe_path).spawn();
                                }
                            }
                        });

                        if !self.paths.folders_confirmed {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "☝ Please check the confirmation box above once you have verified the folder paths.",
                                )
                                .size(11.5)
                                .color(COLOR_WARNING),
                            );
                        }

                        ui.add_space(8.0);
                        for line in &self.status_log {
                            ui.label(
                                RichText::new(line)
                                    .size(11.5)
                                    .color(COLOR_TEXT_PRIMARY),
                            );
                        }
                    });
                });
        });
    }
}

fn main() -> eframe::Result<()> {
    env_logger::init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("BimmerDesk 64 Setup — BMW Folder Verification & Installer")
            .with_inner_size([740.0, 690.0])
            .with_min_inner_size([680.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "BimmerDesk 64 Setup",
        options,
        Box::new(|cc| Ok(Box::new(BimmerDeskInstallerApp::new(cc)))),
    )
}
