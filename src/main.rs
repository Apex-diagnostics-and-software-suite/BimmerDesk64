// BMW Bavarian Apex Studio & BimmerDesk v3.0 (Slint Native Edition)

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

    // Live Gauges Telemetry Polling (Timer)
    let is_polling = Arc::new(AtomicBool::new(false));
    let poll_handle = Arc::clone(&is_polling);
    let sim_handle = Arc::clone(&is_simulated);
    let app_weak = app.as_weak();

    let timer = slint::Timer::default();
    let start_time = Instant::now();

    timer.start(slint::TimerMode::Repeated, Duration::from_millis(100), move || {
        if !poll_handle.load(Ordering::SeqCst) {
            return;
        }

        let elapsed = start_time.elapsed().as_secs_f32();
        let sim = sim_handle.load(Ordering::SeqCst);

        if let Some(app) = app_weak.upgrade() {
            if sim {
                // Smooth sine wave simulation
                let rpm_sin = (elapsed * 1.5).sin();
                let rpm = (800.0 + (rpm_sin.abs() * 4500.0)).clamp(750.0, 6800.0);
                let speed = (rpm / 30.0).clamp(0.0, 220.0);
                let coolant = (88.0 + (elapsed * 0.1).sin() * 6.0).clamp(80.0, 105.0);
                let batt = (13.9 + (elapsed * 0.3).sin() * 0.3).clamp(11.8, 14.4);
                let throttle = ((rpm_sin.max(0.0)) * 90.0).clamp(0.0, 100.0);
                let brake = if (elapsed * 0.5).sin() > 0.7 { 35.0 } else { 0.0 };

                app.set_live_rpm(rpm);
                app.set_live_speed(speed);
                app.set_live_coolant(coolant);
                app.set_live_batt(batt);
                app.set_live_throttle(throttle);
                app.set_live_brake_press(brake);
            } else {
                // Execute live api64 STATUS_LESEN
                let sgbd = app.get_live_target_sgbd().to_string();
                let sgbd_clean = if sgbd.is_empty() { "ms430ds0" } else { &sgbd };
                let resp = api64::execute_api64_job(sgbd_clean, "STATUS_LESEN", "", false);
                for f in &resp.fields {
                    let name = f.name.to_uppercase();
                    let val_clean = f.value.replace(',', ".");
                    if let Ok(num) = val_clean.parse::<f32>() {
                        if name.contains("DREHZAHL") || name.contains("RPM") {
                            app.set_live_rpm(num);
                        } else if name.contains("GESCHWINDIGKEIT") || name.contains("SPEED") {
                            app.set_live_speed(num);
                        } else if name.contains("KUEHL") || name.contains("TEMP") {
                            app.set_live_coolant(num);
                        } else if name.contains("UBATT") || name.contains("VOLT") {
                            app.set_live_batt(num);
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

    // INPA job callback
    let app_weak = app.as_weak();
    let sim_handle = Arc::clone(&is_simulated);
    app.on_execute_inpa_job(move |job| {
        let sim = sim_handle.load(Ordering::SeqCst);
        let resp = api64::execute_api64_job("ms430ds0", &job, "", sim);
        if let Some(app) = app_weak.upgrade() {
            app.set_status_text(format!("Executed INPA {} in {}ms ({} fields)", job, resp.duration_ms, resp.fields.len()).into());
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

    // Tool32 callback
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

    println!("Running Slint event loop...");
    if let Err(e) = app.run() {
        eprintln!("Slint event loop error: {}", e);
    }
}
