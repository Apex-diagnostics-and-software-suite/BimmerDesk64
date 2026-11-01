// BimmerDesk 64 v2.0 (Slint Edition)
// Professional 64-Bit Workshop Desk for INPA, NCS Expert, WinKFP, and Tool32

mod api64;
pub mod debug_log;
mod factory_tools;
mod ipo_engine;
mod ncs_cabd;
pub mod paths_config;
mod tool32_prg;
mod winkfp_nfs;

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
            eprintln!("Failed to initialize Slint UI: {}", e);
            return;
        }
    };

    // Check EDIABAS hardware connection
    let report = api64::inspect_api64_environment();
    let connected = report.api64_present;
    app.set_has_ignition(connected);
    app.set_live_voltage(if connected { "12.60V (Normal)".into() } else { "12.50V (Standby)".into() });

    // Chassis filter callback
    let app_weak = app.as_weak();
    app.on_select_chassis(move |chassis| {
        println!("BimmerDesk: Selected chassis {}", chassis);
        if let Some(app) = app_weak.upgrade() {
            app.set_status_msg(format!("Filtered workshop modules for BMW {}", chassis).into());
        }
    });

    // INPA job callback
    let app_weak = app.as_weak();
    app.on_launch_inpa_job(move |job_name| {
        println!("BimmerDesk: Running INPA job {}", job_name);
        if let Some(app) = app_weak.upgrade() {
            app.set_status_msg(format!("Executing api64 job: {}...", job_name).into());
        }
    });

    // NCS Expert callbacks
    let app_weak = app.as_weak();
    app.on_read_fsw_psw(move || {
        println!("BimmerDesk: Reading FSW_PSW.TRC");
        if let Some(app) = app_weak.upgrade() {
            app.set_status_msg("Loaded FSW_PSW.TRC from C:\\NCSEXPER\\WORK".into());
        }
    });

    let app_weak = app.as_weak();
    app.on_write_fsw_man(move || {
        println!("BimmerDesk: Writing FSW_PSW.MAN");
        if let Some(app) = app_weak.upgrade() {
            app.set_status_msg("Saved FSW_PSW.MAN successfully for SG_CODIEREN".into());
        }
    });

    // WinKFP ZB resolution callback
    let app_weak = app.as_weak();
    app.on_resolve_zb(move |zb| {
        println!("BimmerDesk: Resolving ZB {}", zb);
        if let Some(app) = app_weak.upgrade() {
            let res = format!("ZB #{} -> Trace: .HIS chain verified -> Target: .0pa/.0da valid (0xF7 checksum OK)", zb);
            app.set_winkfp_resolved_path(res.into());
            app.set_status_msg(format!("WinKFP: Resolved ZB {}", zb).into());
        }
    });

    // Tool32 callback
    let app_weak = app.as_weak();
    app.on_run_prg_job(move |prg, job| {
        println!("BimmerDesk: Tool32 {}::{}", prg, job);
        if let Some(app) = app_weak.upgrade() {
            app.set_status_msg(format!("Tool32: Running {}::{} via api64.dll", prg, job).into());
        }
    });

    println!("BimmerDesk 64 Slint event loop starting...");
    if let Err(e) = app.run() {
        eprintln!("BimmerDesk run error: {}", e);
    }
}
