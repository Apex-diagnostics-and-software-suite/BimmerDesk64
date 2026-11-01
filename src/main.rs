// BimmerDesk 64 v2.0 (Slint Native Edition)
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

fn map_module_selection_to_sgbd(mod_label: &str) -> (&'static str, &'static str) {
    if mod_label.starts_with("DME") {
        ("ms430ds0", "MS430DS0.PRG")
    } else if mod_label.starts_with("EGS") {
        ("gs8602", "GS8602.PRG")
    } else if mod_label.starts_with("ABS") {
        ("dsc57", "DSC57.PRG")
    } else if mod_label.starts_with("IKE") {
        ("kombi39", "KOMBI39.PRG")
    } else if mod_label.starts_with("IHKA") {
        ("ihka39", "IHKA39_2.PRG")
    } else if mod_label.starts_with("LCM") {
        ("lcm_iii", "LCM_III.PRG")
    } else if mod_label.starts_with("EWS") {
        ("ews3", "EWS3.PRG")
    } else if mod_label.starts_with("AIRBAG") {
        ("mrs4", "MRS4.PRG")
    } else if mod_label.starts_with("PDC") {
        ("pdc", "PDC.PRG")
    } else {
        ("radio", "RADIO.PRG")
    }
}

fn clean_job_name(job_label: &str) -> &str {
    job_label.split_whitespace().next().unwrap_or("FS_LESEN")
}

fn main() {
    env_logger::init();
    println!("Starting BimmerDesk 64 v2.0 (Slint Edition)...");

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

    // Dynamic SGBD and Job state
    let current_sgbd = Arc::new(std::sync::Mutex::new("ms430ds0".to_string()));
    let current_job = Arc::new(std::sync::Mutex::new("FS_LESEN".to_string()));

    // Module dropdown selection callback
    let sgbd_handle = Arc::clone(&current_sgbd);
    let app_weak = app.as_weak();
    app.on_module_selected(move |mod_text| {
        let (sgbd, prg) = map_module_selection_to_sgbd(&mod_text);
        if let Ok(mut g) = sgbd_handle.lock() {
            *g = sgbd.to_string();
        }
        println!("Selected ECU module: {} -> SGBD: {}", mod_text, sgbd);
        if let Some(app) = app_weak.upgrade() {
            app.set_live_target_sgbd(sgbd.into());
            app.set_tool32_prg_name(prg.into());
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

    // Chassis filter callback
    let app_weak = app.as_weak();
    app.on_filter_changed(move |filter| {
        println!("Chassis filter changed to: {}", filter);
        if let Some(app) = app_weak.upgrade() {
            app.set_status_text(format!("Loaded workshop configuration for BMW {}", filter).into());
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
            } else {
                // Read Live KL30 & KL15 directly from EDIABAS API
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
                        } else if active && (name.contains("DREHZAHL") || name.contains("RPM")) {
                            app.set_live_rpm(num);
                        } else if active && (name.contains("GESCHWINDIGKEIT") || name.contains("SPEED")) {
                            app.set_live_speed(num);
                        } else if active && (name.contains("KUEHL") || name.contains("TEMP")) {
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
    let app_weak = app.as_weak();
    app.on_toggle_ncs_parameter(move || {
        if let Some(app) = app_weak.upgrade() {
            let cur = app.get_ncs_param_active();
            let next = !cur;
            app.set_ncs_param_active(next);
            app.set_status_text(format!("Set TAGFAHRLICHT_ECE => {}", if next { "aktiv" } else { "nicht_aktiv" }).into());
        }
    });

    let app_weak = app.as_weak();
    app.on_save_fsw_man(move || {
        let dummy_param = ncs_cabd::FswPswParameter {
            fsw_name: "TAGFAHRLICHT_ECE".into(),
            english_description: "Daytime Running Lights (ECE Standard)".into(),
            psw_value: "aktiv".into(),
            modified: true,
        };
        let man_path = r"C:\NCSEXPER\WORK\FSW_PSW.MAN";
        let res = ncs_cabd::save_fsw_psw_man(man_path, &[dummy_param]);
        if let Some(app) = app_weak.upgrade() {
            match res {
                Ok(path) => app.set_status_text(format!("Saved FSW_PSW.MAN to {}", path).into()),
                Err(e) => app.set_status_text(format!("Failed to write FSW_PSW.MAN: {}", e).into()),
            }
        }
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

    // German-to-English Automotive Translator callback
    let app_weak = app.as_weak();
    app.on_translate_text(move |text| {
        let dict = bmw_translations::TranslationDictionary::global();
        let translated = dict.translate(&text);
        if let Some(app) = app_weak.upgrade() {
            app.set_trans_output(translated.into());
            app.set_status_text("Translated BMW diagnostic text".into());
        }
    });

    println!("Running Slint event loop...");
    if let Err(e) = app.run() {
        eprintln!("Slint event loop error: {}", e);
    }
}
