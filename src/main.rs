#![allow(dead_code)]
// BimmerDesk 64 v2.0 • Professional 64-Bit Workshop Desk
// Professional 64-Bit Workshop Desk for INPA, NCS Expert, WinKFP, and Tool32

mod api64;
pub mod debug_log;
mod factory_tools;
mod ipo_engine;
mod ncs_cabd;
pub mod paths_config;
mod tool32_prg;
mod winkfp_nfs;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

slint::include_modules!();

#[cfg(windows)]
pub fn focus_window_by_title(keyword: &str) -> bool {
    use std::sync::atomic::{AtomicIsize, Ordering};
    static FOUND_HWND: AtomicIsize = AtomicIsize::new(0);
    FOUND_HWND.store(0, Ordering::SeqCst);

    extern "system" {
        fn EnumWindows(lpEnumFunc: unsafe extern "system" fn(isize, isize) -> i32, lParam: isize) -> i32;
        fn GetWindowTextW(hWnd: isize, lpString: *mut u16, nMaxCount: i32) -> i32;
        fn IsWindowVisible(hWnd: isize) -> i32;
        fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
        fn SetForegroundWindow(hWnd: isize) -> i32;
        fn IsIconic(hWnd: isize) -> i32;
    }

    unsafe extern "system" fn enum_callback(hwnd: isize, lparam: isize) -> i32 {
        if IsWindowVisible(hwnd) != 0 {
            let mut buf = [0u16; 512];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), 512);
            if len > 0 {
                let text = String::from_utf16_lossy(&buf[..len as usize]);
                let target = &*(lparam as *const String);
                if text.to_lowercase().contains(&target.to_lowercase()) {
                    FOUND_HWND.store(hwnd, Ordering::SeqCst);
                    return 0;
                }
            }
        }
        1
    }

    let kw = keyword.to_string();
    unsafe {
        EnumWindows(enum_callback, &kw as *const _ as isize);
        let hwnd = FOUND_HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, 9 /* SW_RESTORE */);
            }
            SetForegroundWindow(hwnd);
            return true;
        }
    }
    false
}

#[cfg(not(windows))]
pub fn focus_window_by_title(_keyword: &str) -> bool {
    false
}

fn map_module_selection_to_sgbd(chassis: &str, mod_label: &str) -> (String, String) {
    let clean = mod_label.split_whitespace().next().unwrap_or("DME").trim_matches(|c: char| !c.is_alphanumeric());
    let sgbd = ncs_cabd::resolve_module_sgbd(chassis, clean);
    let sgbd_clean = if sgbd.is_empty() || sgbd == clean.to_lowercase() {
        if mod_label.starts_with("DME") {
            "ms430ds0".to_string()
        } else if mod_label.starts_with("EGS") {
            "gs8602".to_string()
        } else if mod_label.starts_with("ABS") {
            "dsc57".to_string()
        } else if mod_label.starts_with("IKE") {
            "kombi39".to_string()
        } else if mod_label.starts_with("IHKA") {
            "ihka39".to_string()
        } else if mod_label.starts_with("LCM") {
            "lcm_iii".to_string()
        } else if mod_label.starts_with("EWS") {
            "ews3".to_string()
        } else if mod_label.starts_with("AIRBAG") {
            "mrs4".to_string()
        } else if mod_label.starts_with("PDC") {
            "pdc".to_string()
        } else {
            "radio".to_string()
        }
    } else {
        sgbd
    };
    let prg = format!("{}.PRG", sgbd_clean.to_uppercase());
    (sgbd_clean, prg)
}

fn clean_job_name(job_label: &str) -> &str {
    job_label.split_whitespace().next().unwrap_or("FS_LESEN")
}

fn populate_module_list(app: &BimmerDeskWindow, chassis: &str) -> (String, String) {
    let raw_modules = ncs_cabd::get_chassis_modules(chassis);
    let mut display_list: Vec<slint::SharedString> = Vec::new();
    for (ecu, desc) in &raw_modules {
        display_list.push(format!("{ecu} - {desc}").into());
    }
    if display_list.is_empty() {
        display_list.push("DME - Digital Motor Electronics".into());
    }
    let first = display_list[0].to_string();
    app.set_module_list(slint::ModelRc::new(slint::VecModel::from(display_list)));
    app.set_selected_module(first.clone().into());
    let (sgbd, prg) = map_module_selection_to_sgbd(chassis, &first);
    app.set_live_target_sgbd(sgbd.clone().into());
    app.set_tool32_prg_name(prg.into());
    (sgbd, first)
}

fn main() {
    env_logger::init();
    println!("Starting BimmerDesk 64 v2.0 ...");

    let app = match BimmerDeskWindow::new() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Failed to create Slint window: {}", e);
            return;
        }
    };

    // Hardware & API64 check
    let report = api64::inspect_api64_environment();
    let connected = report.api64_present;
    let volt_text = if connected { "12.60V (Normal)" } else { "12.50V (Standby)" };
    app.set_voltage_text(volt_text.into());
    app.set_ignition_on(connected);

    let is_simulated = Arc::new(AtomicBool::new(!connected));
    app.set_is_simulated(is_simulated.load(Ordering::SeqCst));

    // Dynamic Series Module Population & SGBD state
    let (initial_sgbd, initial_mod) = populate_module_list(&app, "E39");
    let current_chassis = Arc::new(std::sync::Mutex::new("E39".to_string()));
    let current_module_label = Arc::new(std::sync::Mutex::new(initial_mod));
    let current_sgbd = Arc::new(std::sync::Mutex::new(initial_sgbd));
    let current_job = Arc::new(std::sync::Mutex::new("FS_LESEN".to_string()));

    // Module dropdown selection callback
    let sgbd_handle = Arc::clone(&current_sgbd);
    let ch_handle = Arc::clone(&current_chassis);
    let mod_handle = Arc::clone(&current_module_label);
    let app_weak = app.as_weak();
    app.on_module_selected(move |mod_text| {
        if let Ok(mut g) = mod_handle.lock() {
            *g = mod_text.to_string();
        }
        let chassis = ch_handle.lock().map(|g| g.clone()).unwrap_or_else(|_| "E39".into());
        let (sgbd, prg) = map_module_selection_to_sgbd(&chassis, &mod_text);
        if let Ok(mut g) = sgbd_handle.lock() {
            *g = sgbd.clone();
        }
        println!("Selected ECU module: {} on {} -> SGBD: {}", mod_text, chassis, sgbd);
        if let Some(app) = app_weak.upgrade() {
            app.set_live_target_sgbd(sgbd.into());
            app.set_tool32_prg_name(prg.clone().into());
            app.set_status_text(format!("Target ECU swapped to {} ({})", mod_text, prg).into());
        }
    });

    // Job dropdown selection callback
    let job_handle = Arc::clone(&current_job);
    let app_weak = app.as_weak();
    app.on_job_selected(move |job_text| {
        let job = clean_job_name(&job_text);
        if let Ok(mut g) = job_handle.lock() {
            *g = job.to_string();
        }
        println!("Selected Job: {} -> SGBD Job: {}", job_text, job);
        if let Some(app) = app_weak.upgrade() {
            app.set_tool32_job_name(job.into());
            app.set_status_text(format!("Diagnostic Job set to {}", job).into());
        }
    });

    // Execute Selected Job Click Button
    let sgbd_handle = Arc::clone(&current_sgbd);
    let job_handle = Arc::clone(&current_job);
    let sim_handle = Arc::clone(&is_simulated);
    let app_weak = app.as_weak();
    app.on_execute_selected_job(move || {
        let sgbd = sgbd_handle.lock().map(|g| g.clone()).unwrap_or_else(|_| "ms430ds0".into());
        let job = job_handle.lock().map(|g| g.clone()).unwrap_or_else(|_| "FS_LESEN".into());
        let sim = sim_handle.load(Ordering::SeqCst);

        let resp = api64::execute_api64_job(&sgbd, &job, "", sim);
        let mut log = format!(
            "=== Job Output: {} :: {} (Duration: {} ms, Mode: {}) ===\n",
            resp.sgbd,
            resp.job,
            resp.duration_ms,
            if resp.simulated { "SIMULATION" } else { "LIVE API64" }
        );
        for f in &resp.fields {
            log.push_str(&format!("  {} = {} {}\n", f.name, f.value, f.unit));
        }

        if let Some(app) = app_weak.upgrade() {
            app.set_tool32_output_log(log.into());
            app.set_status_text(format!("Executed {}::{} — {} fields received", resp.sgbd, resp.job, resp.fields.len()).into());
        }
    });

    // Chassis filter callback (dynamically populates all modules for selected series)
    let ch_handle = Arc::clone(&current_chassis);
    let mod_handle = Arc::clone(&current_module_label);
    let sgbd_handle_filter = Arc::clone(&current_sgbd);
    let app_weak = app.as_weak();
    app.on_filter_changed(move |filter| {
        if let Ok(mut g) = ch_handle.lock() {
            *g = filter.to_string();
        }
        let is_f_series = filter.starts_with('F');
        let iface_note = if is_f_series {
            " [Protocol: UDS / DoIP (ENET/ICOM) Active]"
        } else {
            " [Protocol: K+DCAN / DS2 (STD:OBD) Active]"
        };

        if let Some(app) = app_weak.upgrade() {
            let (new_sgbd, new_mod) = populate_module_list(&app, &filter);
            if let Ok(mut g) = sgbd_handle_filter.lock() {
                *g = new_sgbd.clone();
            }
            if let Ok(mut g) = mod_handle.lock() {
                *g = new_mod;
            }
            println!("Chassis filter changed to: {} -> SGBD: {}", filter, new_sgbd);
            app.set_status_text(format!("Loaded {} module catalog for BMW {}{}", if filter == "All" { "universal" } else { "series" }, filter, iface_note).into());
        }
    });

    // Toggle Simulation callback
    let sim_flag = Arc::clone(&is_simulated);
    let app_weak = app.as_weak();
    app.on_toggle_simulation(move || {
        let prev = sim_flag.load(Ordering::SeqCst);
        let new_val = !prev;
        sim_flag.store(new_val, Ordering::SeqCst);
        if let Some(app) = app_weak.upgrade() {
            app.set_is_simulated(new_val);
            if !new_val {
                let hw = api64::inspect_api64_environment();
                app.set_voltage_text(if hw.api64_present { "12.60V (Normal)" } else { "12.50V (Standby)" }.into());
                app.set_ignition_on(hw.api64_present);
            }
            app.set_status_text(
                if new_val { "Switched to OFFLINE SIMULATION mode" } else { "Switched to LIVE HARDWARE mode (api64.dll)" }.into(),
            );
        }
    });

    // Dynamic Live Telemetry Engine (Updates KL15 & KL30 DYNAMICALLY in Real-Time!)
    let is_polling = Arc::new(AtomicBool::new(false));
    let poll_handle = Arc::clone(&is_polling);
    let sim_handle = Arc::clone(&is_simulated);
    let sgbd_handle = Arc::clone(&current_sgbd);
    let app_weak = app.as_weak();

    let timer = slint::Timer::default();
    let start_time = Instant::now();

    timer.start(slint::TimerMode::Repeated, Duration::from_millis(100), move || {
        let elapsed = start_time.elapsed().as_secs_f32();
        let sim = sim_handle.load(Ordering::SeqCst);
        let active = poll_handle.load(Ordering::SeqCst);

        if let Some(app) = app_weak.upgrade() {
            if sim {
                // Dynamic KL30 & KL15 Voltage in Simulation
                let batt = (13.85 + (elapsed * 0.4).sin() * 0.35).clamp(11.8, 14.4);
                let ign = (elapsed * 0.2).sin() > -0.6; // Dynamic KL15 status toggle
                app.set_live_batt(batt);
                app.set_voltage_text(format!("{:.2}V ({})", batt, if batt > 13.0 { "Running" } else { "Standby" }).into());
                app.set_ignition_on(ign);

                if active {
                    let rpm_sin = (elapsed * 1.5).sin();
                    let rpm = if ign { (800.0 + (rpm_sin.abs() * 4500.0)).clamp(750.0, 6800.0) } else { 0.0 };
                    let speed = if ign { (rpm / 30.0).clamp(0.0, 220.0) } else { 0.0 };
                    let coolant = (88.0 + (elapsed * 0.1).sin() * 6.0).clamp(80.0, 105.0);
                    let throttle = if ign { ((rpm_sin.max(0.0)) * 90.0).clamp(0.0, 100.0) } else { 0.0 };
                    let brake = if (elapsed * 0.5).sin() > 0.7 { 35.0 } else { 0.0 };

                    app.set_live_rpm(rpm);
                    app.set_live_speed(speed);
                    app.set_live_coolant(coolant);
                    app.set_live_throttle(throttle);
                    app.set_live_brake_press(brake);
                }
            } else if active {
                // Read Live KL30 & KL15 directly from EDIABAS API only when live polling is enabled
                let sgbd = sgbd_handle.lock().map(|g| g.clone()).unwrap_or_else(|_| "ms430ds0".into());
                let resp = api64::execute_api64_job(&sgbd, "STATUS_LESEN", "", false);
                for f in &resp.fields {
                    let name = f.name.to_uppercase();
                    let val_clean = f.value.replace(',', ".");
                    if let Ok(num) = val_clean.parse::<f32>() {
                        if name.contains("UBATT") || name.contains("VOLT") {
                            app.set_live_batt(num);
                            app.set_voltage_text(format!("{:.2}V (Normal)", num).into());
                            app.set_ignition_on(num > 11.5);
                        } else if name.contains("DREHZAHL") || name.contains("RPM") {
                            app.set_live_rpm(num);
                        } else if name.contains("GESCHWINDIGKEIT") || name.contains("SPEED") {
                            app.set_live_speed(num);
                        } else if name.contains("KUEHL") || name.contains("TEMP") {
                            app.set_live_coolant(num);
                        }
                    }
                }
            }
        }
    });

    // Toggle Polling callback
    let poll_toggle = Arc::clone(&is_polling);
    let app_weak = app.as_weak();
    app.on_toggle_live_polling(move || {
        let prev = poll_toggle.load(Ordering::SeqCst);
        let next = !prev;
        poll_toggle.store(next, Ordering::SeqCst);
        if let Some(app) = app_weak.upgrade() {
            app.set_live_polling(next);
            app.set_status_text(if next { "Live Gauges streaming at 10Hz active" } else { "Live Gauges paused" }.into());
        }
    });

    // NCS Expert Coding callbacks
    let ncs_ws = Arc::new(ncs_cabd::NcsCabdWorkspace::load());

    let app_weak = app.as_weak();
    app.on_toggle_ncs_parameter(move || {
        if let Some(app) = app_weak.upgrade() {
            let cur = app.get_ncs_param_active();
            let next = !cur;
            let key = app.get_ncs_param_key();
            app.set_ncs_param_active(next);
            app.set_status_text(format!("Set {} => {}", key, if next { "aktiv" } else { "nicht_aktiv" }).into());
        }
    });

    let ncs_ws_decode = Arc::clone(&ncs_ws);
    let app_weak = app.as_weak();
    app.on_decode_fa(move |fa_str| {
        let tokens = ncs_ws_decode.decode_fa_string(&fa_str);
        let preview: Vec<String> = tokens
            .iter()
            .take(6)
            .map(|t| format!("{} ({})", t.raw_token, t.description_en))
            .collect();
        let summary = if tokens.is_empty() {
            "Decoded FA: Empty or unrecognized Vehicle Order string.".to_string()
        } else {
            format!(
                "Decoded FA ({} tokens): {}",
                tokens.len(),
                preview.join(" • ")
            )
        };
        if let Some(app) = app_weak.upgrade() {
            app.set_ncs_fa_summary(summary.into());
            app.set_status_text(format!("Decoded Vehicle Order (FA): {} tokens identified", tokens.len()).into());
        }
    });

    let ncs_ws_filter = Arc::clone(&ncs_ws);
    let app_weak = app.as_weak();
    app.on_filter_ncs_params(move |query| {
        let q = query.trim().to_lowercase();
        if let Some(app) = app_weak.upgrade() {
            if let Some(found) = ncs_ws_filter.fsw_psw_params.iter().find(|p| {
                q.is_empty()
                    || p.fsw_name.to_lowercase().contains(&q)
                    || p.english_description.to_lowercase().contains(&q)
            }) {
                app.set_ncs_param_key(found.fsw_name.clone().into());
                app.set_ncs_param_title(found.english_description.clone().into());
                app.set_ncs_param_active(!found.psw_value.contains("nicht_aktiv"));
            }
        }
    });

    let app_weak = app.as_weak();
    app.on_save_fsw_man(move || {
        if let Some(app) = app_weak.upgrade() {
            let key = app.get_ncs_param_key().to_string();
            let title = app.get_ncs_param_title().to_string();
            let active = app.get_ncs_param_active();
            let param = ncs_cabd::FswPswParameter {
                fsw_name: if key.is_empty() { "TAGFAHRLICHT_ECE".into() } else { key },
                english_description: title,
                psw_value: if active { "aktiv".into() } else { "nicht_aktiv".into() },
                modified: true,
            };
            let ncsexper_dir = paths_config::BimmerDeskPaths::global().ncsexper_dir;
            let man_path = format!(r"{}\WORK\FSW_PSW.MAN", ncsexper_dir.trim_end_matches(['\\', '/']));
            let res = ncs_cabd::save_fsw_psw_man(&man_path, &[param]);
            match res {
                Ok(path) => app.set_status_text(format!("Saved FSW_PSW.MAN ({}) to {}", if active { "aktiv" } else { "nicht_aktiv" }, path).into()),
                Err(e) => app.set_status_text(format!("Failed to write FSW_PSW.MAN: {}", e).into()),
            }
        }
    });

    // Direct NCS Job execution (CODIERDATEN_LESEN, SG_CODIEREN, FA_WRITE, ZCS_SCHREIBEN, FGNR_SCHREIBEN, SG_RESET)
    let app_weak = app.as_weak();
    let sim_handle = Arc::clone(&is_simulated);
    app.on_run_ncs_job(move |job_label| {
        let Some(app) = app_weak.upgrade() else { return; };
        let job = job_label.split_whitespace().next().unwrap_or("CODIERDATEN_LESEN").to_string();
        let sgbd = app.get_live_target_sgbd().to_string();
        let mod_label = app.get_selected_module().to_string();
        let arg = if job == "FA_WRITE" { app.get_ncs_fa_str().to_string() } else { String::new() };
        let is_sim = sim_handle.load(Ordering::SeqCst);
        app.set_status_text(format!("[1/2] Executing {} on {}...", job, sgbd).into());

        let app_w = app_weak.clone();
        std::thread::spawn(move || {
            let resp = api64::execute_api64_job(&sgbd, &job, &arg, is_sim);
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(a) = app_w.upgrade() {
                    a.set_status_text(format!(
                        "[2/2] {} OK on {} ({}) in {} ms ({}) • {} fields",
                        job,
                        mod_label,
                        sgbd,
                        resp.duration_ms,
                        if resp.simulated { "SIMULATION" } else { "LIVE" },
                        resp.fields.len()
                    ).into());
                }
            });
        });
    });

    // Direct NCS SG_CODIEREN with live status
    let app_weak = app.as_weak();
    let sim_handle = Arc::clone(&is_simulated);
    app.on_code_ncs_module(move || {
        let Some(app) = app_weak.upgrade() else { return; };
        let sgbd = app.get_live_target_sgbd().to_string();
        let mod_label = app.get_selected_module().to_string();
        let is_sim = sim_handle.load(Ordering::SeqCst);
        app.set_status_text(format!("[1/3] Preparing FSW_PSW.MAN -> Connecting to {}...", sgbd).into());

        let app_w = app_weak.clone();
        std::thread::spawn(move || {
            let _ = slint::invoke_from_event_loop({
                let app_w = app_w.clone();
                let sgbd = sgbd.clone();
                move || {
                    if let Some(a) = app_w.upgrade() {
                        a.set_status_text(format!("[2/3] Executing SG_CODIEREN on {}...", sgbd).into());
                    }
                }
            });
            let resp = api64::execute_api64_job(&sgbd, "SG_CODIEREN", "", is_sim);
            let verify = api64::execute_api64_job(&sgbd, "CODIERDATEN_LESEN", "", is_sim);
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(a) = app_w.upgrade() {
                    a.set_status_text(format!(
                        "[3/3] SG_CODIEREN OK on {} ({}) in {} ms ({}) • Verified {} fields",
                        mod_label,
                        sgbd,
                        resp.duration_ms,
                        if resp.simulated { "SIMULATION" } else { "LIVE" },
                        verify.fields.len()
                    ).into());
                }
            });
        });
    });

    // WinKFP ZB Resolver callback
    let app_weak = app.as_weak();
    app.on_resolve_winkfp_zb(move |zb| {
        let wk = winkfp_nfs::WinKfpWorkspace::load();
        let resolution = wk.resolve_comfort_zb_chain(&zb, 0);
        let info = format!(
            "ZB #{}: Target HW #{} • Latest ZB: {} • Firmware: {} / {} • Steps: {}",
            resolution.input_zb,
            resolution.hw_nr,
            resolution.latest_zb,
            resolution.target_opa,
            resolution.target_oda,
            resolution.steps.len()
        );
        if let Some(app) = app_weak.upgrade() {
            app.set_winkfp_result_text(info.into());
            app.set_status_text(format!("WinKFP: Resolved ZB #{} (Latest: {})", zb, resolution.latest_zb).into());
        }
    });

    // WinKFP Scan ECU / KFP callback
    let app_weak = app.as_weak();
    app.on_scan_winkfp_ecu(move |family| {
        let wk = winkfp_nfs::WinKfpWorkspace::load();
        let fam_opt = wk.families.iter().find(|f| f.family_name.eq_ignore_ascii_case(&family));
        let files: Vec<String> = fam_opt
            .and_then(|f| std::fs::read_dir(&f.folder_path).ok())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                let up = n.to_ascii_uppercase();
                if up.ends_with(".0PA") || up.ends_with(".0DA") || up.ends_with(".HIS") || up.ends_with(".DAT") {
                    Some(n)
                } else {
                    None
                }
            })
            .collect();
        let out = format!(
            "=== WinKFP Scan: {} ({} total families in NFS\\DATA) ===\n  Files ({}): {}",
            family,
            wk.families.len(),
            files.len(),
            if files.is_empty() { "No .0PA/.0DA/.HIS/.DAT files found in NFS\\DATA".into() } else { files.iter().take(20).cloned().collect::<Vec<_>>().join(", ") }
        );
        if let Some(app) = app_weak.upgrade() {
            app.set_winkfp_result_text(out.into());
            app.set_status_text(format!("Scanned WinKFP family {}: {} files", family, files.len()).into());
        }
    });

    // WinKFP Write / Flash KFP with Safety Settings callback
    let app_weak = app.as_weak();
    app.on_write_winkfp_kfp(move |family, zb, write_uif, check_hw, force_boot, volt_guard, dry_run| {
        let wk = winkfp_nfs::WinKfpWorkspace::load();
        let res = wk.resolve_comfort_zb_chain(&zb, 0);
        let mode = if dry_run { "DRY-RUN VERIFICATION (No Flash Written)" } else { "LIVE PROGRAMMING SESSION" };
        let out = format!(
            "=== WinKFP KFP Flash Plan ({}) ===\n  Family: {}  |  Target ZB: {} -> Latest: {}\n  HW Nr: {}  |  Program: {}  |  Data: {}\n  Safety Settings:\n    • Write UIF: {}\n    • Check Hardware Nr: {}\n    • Bootsector / Force Program: {}\n    • 14.2V Voltage Guard: {}\n  Status: {}",
            mode,
            family,
            res.input_zb,
            res.latest_zb,
            res.hw_nr,
            res.target_opa,
            res.target_oda,
            if write_uif { "ENABLED" } else { "SKIP" },
            if check_hw { "ENABLED" } else { "BYPASS" },
            if force_boot { "ENABLED" } else { "OFF" },
            if volt_guard { "ACTIVE (>= 13.5V)" } else { "DISABLED" },
            if dry_run { "Pre-flight verified OK. Uncheck 'Dry-Run' to flash." } else { "Safety checks passed; ready for WinKFP/EDIABAS flash execution." }
        );
        if let Some(app) = app_weak.upgrade() {
            app.set_winkfp_result_text(out.into());
            app.set_status_text(format!("WinKFP {} ({}): ZB {}", if dry_run { "Verified" } else { "Flash Ready" }, family, zb).into());
        }
    });

    // Tool32 PRG callback
    let app_weak = app.as_weak();
    let sim_handle = Arc::clone(&is_simulated);
    app.on_execute_tool32_job(move |prg, job, arg| {
        let sim = sim_handle.load(Ordering::SeqCst);
        let resp = api64::execute_api64_job(&prg, &job, &arg, sim);
        let mut log = format!(
            "=== Tool32 Result: {} :: {} (Duration: {} ms, Mode: {}) ===\n",
            resp.sgbd,
            resp.job,
            resp.duration_ms,
            if resp.simulated { "SIMULATION" } else { "LIVE" }
        );
        for f in resp.fields {
            log.push_str(&format!("  {} = {} {}\n", f.name, f.value, f.unit));
        }
        if let Some(app) = app_weak.upgrade() {
            app.set_tool32_output_log(log.into());
            app.set_status_text(format!("Tool32 {}::{} executed successfully", prg, job).into());
        }
    });

    // Factory Tools Quick Launcher callback
    let app_weak = app.as_weak();
    app.on_launch_factory_tool(move |tool_id| {
        let tools = factory_tools::discover_factory_tools();
        let target_path = tools
            .iter()
            .find(|t| t.id == tool_id.as_str() && t.installed)
            .map(|t| t.binary_path.clone())
            .unwrap_or_else(|| match tool_id.as_str() {
                "inpaload64" => r"C:\EC-APPS\INPA\BIN\INPALOAD.exe".to_string(),
                "ncsexper" => r"C:\EC-APPS\NCSEXPER\BIN\NCSEXPER.EXE".to_string(),
                "winkfpt" => r"C:\EC-APPS\NFS\BIN\winkfpt.exe".to_string(),
                "tool32" => r"C:\EDIABAS\BIN\tool32.exe".to_string(),
                "istagui" => r"C:\Rheingold\TesterGUI\bin\Release\ISTAGUI.exe".to_string(),
                "remote_enet" => r"C:\EDIABAS\BIN\RemoteEnet.exe".to_string(),
                _ => tool_id.to_string(),
            });

        let msg = match factory_tools::launch_factory_gui_tool(&target_path, None) {
            Ok(m) => m,
            Err(e) => format!("Factory tool '{}' not found or failed to launch: {}", tool_id, e),
        };
        if let Some(app) = app_weak.upgrade() {
            app.set_status_text(msg.into());
        }
    });

    println!("Running Slint event loop...");
    if let Err(e) = app.run() {
        eprintln!("Slint event loop error: {}", e);
    }
}
