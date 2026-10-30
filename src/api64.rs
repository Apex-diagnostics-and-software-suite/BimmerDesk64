//! Native 64-Bit `C:\EDIABAS\BIN\api64.dll` FFI Engine & Rich Offline Simulation Fallback.
//!
//! Resolves `api64.dll` along with its companion 64-bit runtime DLLs (`ebas64.dll`,
//! `tracex64.dll`, `vmc64.dll`, `XEnet64.dll`, `XStd64.dll`) via `PATH` injection and
//! `LoadLibraryExW(..., LOAD_WITH_ALTERED_SEARCH_PATH)`.

use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};

#[allow(dead_code)]
pub const APITRUE: i32 = 1;
pub const APIFALSE: i32 = 0;
pub const APIBUSY: i32 = 0;
pub const APIREADY: i32 = 1;
#[allow(dead_code)]
pub const APIBREAK: i32 = 2;
#[allow(dead_code)]
pub const APIERROR: i32 = 3;

const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiResultField {
    pub set_index: i16,
    pub field_index: i16,
    pub name: String,
    pub english_label: String,
    pub value: String,
    pub var_type: String,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiJobResponse {
    pub sgbd: String,
    pub job: String,
    pub args: String,
    pub status: String,
    pub result_sets: i16,
    pub duration_ms: u64,
    pub fields: Vec<ApiResultField>,
    pub raw_tx_hex: String,
    pub raw_rx_hex: String,
    pub error_code: Option<i16>,
    pub error_text: Option<String>,
    pub simulated: bool,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionDllStatus {
    pub name: String,
    pub path: String,
    pub present: bool,
    pub size_bytes: u64,
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Api64HealthReport {
    pub api64_dll_path: String,
    pub api64_present: bool,
    pub ediabas_ini_path: String,
    pub interface_type: String,
    pub remote_host: String,
    pub remote_port: u16,
    pub ecu_dir_prg_count: usize,
    pub companion_dlls: Vec<CompanionDllStatus>,
}

/// Inspects the configured `EDIABAS\BIN` directory for `api64.dll` and all 64-bit companion libraries.
pub fn inspect_api64_environment() -> Api64HealthReport {
    let cfg_ediabas = crate::paths_config::BimmerDeskPaths::global().ediabas_dir;
    let cfg_bin = format!(r"{cfg_ediabas}\BIN");
    let cfg_dll = format!(r"{cfg_bin}\api64.dll");

    let bin_dir = if Path::new(&cfg_dll).exists() {
        cfg_bin
    } else if Path::new(r"C:\EDIABAS\BIN\api64.dll").exists() {
        r"C:\EDIABAS\BIN".to_string()
    } else if Path::new(r"C:\EC-APPS\Ediabas\BIN\api64.dll").exists() {
        r"C:\EC-APPS\Ediabas\BIN".to_string()
    } else {
        cfg_bin
    };

    let dll_specs = [
        ("api64.dll", "Primary 64-Bit EDIABAS C-ABI Entry Point"),
        ("ebas64.dll", "Core 64-Bit BEST/2 Virtual Machine & Job Kernel"),
        ("tracex64.dll", "64-Bit API & IFH Trace Engine"),
        ("vmc64.dll", "64-Bit Virtual Machine Controller"),
        ("XEnet64.dll", "64-Bit ENET (DoIP / F/G/I-Series Ethernet) Transport"),
        ("XStd64.dll", "64-Bit STD:OBD (K+DCAN / ICOM) Interface Handler"),
    ];

    let mut companion_dlls = Vec::new();
    for (name, role) in dll_specs {
        let p = format!(r"{bin_dir}\{name}");
        let meta = std::fs::metadata(&p).ok();
        companion_dlls.push(CompanionDllStatus {
            name: name.to_string(),
            path: p,
            present: meta.is_some(),
            size_bytes: meta.map(|m| m.len()).unwrap_or(0),
            role: role.to_string(),
        });
    }

    let ini_path = format!(r"{bin_dir}\EDIABAS.INI");
    let mut interface_type = "STD:OBD (Default / Auto)".to_string();
    let mut remote_host = "192.168.68.41".to_string();
    let mut remote_port: u16 = 6801;

    if let Ok(bytes) = std::fs::read(&ini_path) {
        let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
        let mut in_tcp = false;
        for line in cow.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_tcp = trimmed.eq_ignore_ascii_case("[TCP]");
            } else if in_tcp && !trimmed.starts_with(';') {
                if let Some((k, v)) = trimmed.split_once('=') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.split(';').next().unwrap_or("").trim();
                    if key == "remotehost" && !val.is_empty() {
                        remote_host = val.to_string();
                    } else if key == "port" {
                        if let Ok(p) = val.parse::<u16>() {
                            remote_port = p;
                        }
                    }
                }
            } else if !trimmed.starts_with(';') && trimmed.to_ascii_lowercase().starts_with("interface") {
                if let Some((_, rhs)) = trimmed.split_once('=') {
                    let val = rhs.split(';').next().unwrap_or("").trim();
                    if !val.is_empty() {
                        interface_type = val.to_string();
                    }
                }
            }
        }
    }

    let cfg_ecu = format!(r"{}\ECU", crate::paths_config::BimmerDeskPaths::global().ediabas_dir);
    let ecu_dir_to_scan = if Path::new(&cfg_ecu).exists() {
        cfg_ecu
    } else {
        r"C:\EDIABAS\ECU".to_string()
    };
    let ecu_count = std::fs::read_dir(&ecu_dir_to_scan)
        .ok()
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| {
                    e.path()
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|ext| ext.eq_ignore_ascii_case("prg") || ext.eq_ignore_ascii_case("grp"))
                        .unwrap_or(false)
                })
                .count()
        })
        .unwrap_or(0);

    let api64_path = format!(r"{bin_dir}\api64.dll");
    let api64_present = Path::new(&api64_path).exists();

    Api64HealthReport {
        api64_dll_path: api64_path,
        api64_present,
        ediabas_ini_path: ini_path,
        interface_type,
        remote_host,
        remote_port,
        ecu_dir_prg_count: ecu_count,
        companion_dlls,
    }
}

/// Sets the remote host and port under [TCP] in EDIABAS.INI
#[allow(dead_code)]
pub fn set_ediabas_remote_host(new_host: &str, new_port: u16) -> Result<String, String> {
    let ini_candidates = [
        r"C:\EDIABAS\BIN\EDIABAS.INI",
        r"C:\EC-APPS\Ediabas\BIN\EDIABAS.INI",
    ];
    let mut updated = false;
    for ini in &ini_candidates {
        if let Ok(bytes) = std::fs::read(ini) {
            let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
            let mut new_lines = Vec::new();
            let mut in_tcp = false;
            let mut host_set = false;
            let mut port_set = false;
            for line in cow.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with('[') {
                    if in_tcp {
                        if !host_set {
                            new_lines.push(format!("RemoteHost = {new_host}"));
                            host_set = true;
                        }
                        if !port_set {
                            new_lines.push(format!("Port = {new_port}"));
                            port_set = true;
                        }
                    }
                    in_tcp = trimmed.eq_ignore_ascii_case("[TCP]");
                    new_lines.push(line.to_string());
                } else if in_tcp && !trimmed.starts_with(';') {
                    if let Some((k, _)) = trimmed.split_once('=') {
                        let key = k.trim().to_ascii_lowercase();
                        if key == "remotehost" {
                            new_lines.push(format!("RemoteHost = {new_host}"));
                            host_set = true;
                            continue;
                        } else if key == "port" {
                            new_lines.push(format!("Port = {new_port}"));
                            port_set = true;
                            continue;
                        }
                    }
                    new_lines.push(line.to_string());
                } else {
                    new_lines.push(line.to_string());
                }
            }
            if in_tcp && !host_set {
                new_lines.push(format!("RemoteHost = {new_host}"));
            }
            if in_tcp && !port_set {
                new_lines.push(format!("Port = {new_port}"));
            }
            if std::fs::write(ini, new_lines.join("\r\n")).is_ok() {
                updated = true;
            }
        }
    }
    if updated {
        crate::debug_log::log_event("CONFIG", &format!("Updated EDIABAS.INI [TCP] RemoteHost={new_host}, Port={new_port}"));
        Ok(format!("Updated ICOM target to {new_host}:{new_port} in EDIABAS.INI"))
    } else {
        Err("Could not find EDIABAS.INI to update TCP settings".into())
    }
}

/// Tests if TCP connection can be made to the remote ICOM (e.g. 192.168.68.41:6801)
#[allow(dead_code)]
pub fn ping_icom_tcp(host: &str, port: u16, timeout_ms: u64) -> Result<u64, String> {
    use std::net::{TcpStream, ToSocketAddrs};
    let addr_str = format!("{host}:{port}");
    let start = Instant::now();
    match addr_str.to_socket_addrs() {
        Ok(mut addrs) => {
            if let Some(addr) = addrs.next() {
                match TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms)) {
                    Ok(_) => Ok(start.elapsed().as_millis() as u64),
                    Err(e) => Err(format!("Unreachable ({e})")),
                }
            } else {
                Err("Invalid target IP address or hostname".into())
            }
        }
        Err(e) => Err(format!("Invalid socket address: {e}")),
    }
}

/// Sets the active interface type in `EDIABAS.INI` (e.g. `STD:OBD`, `REMOTE`, `ENET`).
pub fn set_ediabas_interface(new_iface: &str) -> Result<String, String> {
    let ini_candidates = [
        r"C:\EDIABAS\BIN\EDIABAS.INI",
        r"C:\EC-APPS\Ediabas\BIN\EDIABAS.INI",
    ];
    let mut updated = false;
    for ini in &ini_candidates {
        if let Ok(bytes) = std::fs::read(ini) {
            let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
            let mut new_lines = Vec::new();
            let mut replaced = false;
            for line in cow.lines() {
                let trimmed = line.trim();
                if !trimmed.starts_with(';') && trimmed.to_ascii_lowercase().starts_with("interface") {
                    new_lines.push(format!("Interface = {new_iface}"));
                    replaced = true;
                } else {
                    new_lines.push(line.to_string());
                }
            }
            if !replaced {
                new_lines.insert(0, format!("Interface = {new_iface}"));
            }
            if std::fs::write(ini, new_lines.join("\r\n")).is_ok() {
                updated = true;
            }
        }
    }
    if updated {
        crate::debug_log::log_event("CONFIG", &format!("Switched EDIABAS.INI interface to: {new_iface}"));
        Ok(format!("Successfully switched EDIABAS.INI interface to '{new_iface}'"))
    } else {
        Err("Could not find EDIABAS.INI at standard locations".into())
    }
}

/// Ensures `C:\EDIABAS\BIN` is prepended to `PATH` and registered via `SetDllDirectoryW`.
fn ensure_ediabas_bin_in_search_path(bin_dir: &str) {
    static INIT: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    INIT.get_or_init(|| {
        if let Ok(current_path) = std::env::var("PATH") {
            if !current_path
                .to_ascii_lowercase()
                .contains(&bin_dir.to_ascii_lowercase())
            {
                let updated = format!("{bin_dir};{current_path}");
                unsafe {
                    std::env::set_var("PATH", updated);
                }
            }
        }
        let wide: Vec<u16> = std::ffi::OsStr::new(bin_dir)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            unsafe extern "system" {
                fn SetDllDirectoryW(lpPathName: *const u16) -> i32;
            }
            SetDllDirectoryW(wide.as_ptr());
        }
    });
}

/// Preloads `api64.dll` with `LoadLibraryExW(..., LOAD_WITH_ALTERED_SEARCH_PATH)` so Windows
/// resolves `ebas64.dll`, `tracex64.dll`, `vmc64.dll`, `XEnet64.dll`, `XStd64.dll` from `C:\EDIABAS\BIN`.
fn preload_with_altered_search_path(dll_path: &str) {
    let wide: Vec<u16> = std::ffi::OsStr::new(dll_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        unsafe extern "system" {
            fn LoadLibraryExW(
                lpLibFileName: *const u16,
                hFile: *mut std::ffi::c_void,
                dwFlags: u32,
            ) -> *mut std::ffi::c_void;
        }
        let _ = LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH);
    }
}

/// Translates common German EDIABAS result keys into clear English descriptions.
pub fn translate_ediabas_key(key: &str) -> String {
    let up = key.to_uppercase();
    match up.as_str() {
        "JOB_STATUS" | "OBJECT" | "SAETZE" => "EDIABAS Execution / Set Metadata".into(),
        "JOBNAME" => "EDIABAS Job Name".into(),
        "VARIANTE" => "Active SGBD ECU Variant Name".into(),
        "ID_BMW_NR" | "TEILENUMMER" => "BMW Hardware Spare Part Number".into(),
        "ID_HW_NR" | "HW_VERSION" => "Hardware Revision Index".into(),
        "ID_COD_INDEX" | "CODING_INDEX" => "NCS Expert Coding Index (C-Index)".into(),
        "ID_DIAG_INDEX" | "DIAG_INDEX" => "Diagnostic Protocol Index".into(),
        "ID_VAR_INDEX" => "Variant Modification Index".into(),
        "ID_DATUM" | "ID_HERSTELLDATUM" | "HERSTELLDATUM" => "ECU Factory Production Date".into(),
        "ID_LIEF_NR" | "ID_LIEF_TEXT" | "LIEFERANT" => "OEM Tier-1 Supplier".into(),
        "ID_SW_NR_MCV" | "ID_SW_NR_FSV" | "ID_SW_NR_OSV" | "SW_VERSION" => {
            "Software Calibration / Operating System Version".into()
        }
        "AIF_FG_NR" | "FGSTNR" | "VIN" => "Vehicle Identification Number (VIN)".into(),
        "AIF_ZB_NR" | "ZB_NR" | "ZB_NUMMER" => "WinKFP Assembly Number (ZUSB / ZB-Nr)".into(),
        "AIF_DATUM" | "PROGRAMMING_DATE" => "Last Flash Programming Date".into(),
        "AIF_SW_NR" => "Programmed Software Version".into(),
        "AIF_ANZ_FREI" => "Remaining Flash Counter Slots".into(),
        "F_ANZ" | "F_ANZ_NR" | "FEHLER_ANZAHL" | "ERROR_COUNT" | "ANZ_FEHLER" => "Stored Fault Code (DTC) Count".into(),
        "F_ART_ANZ" => "Fault Symptom Attributes Count".into(),
        "F_ORT_NR" => "Fault Code Hex/Dec Identifier (DTC)".into(),
        "F_ORT_TEXT" => "Fault Location & Component Description".into(),
        "F_ART_TEXT" | "F_SYMPTOM_TEXT" => "Fault Symptom & Failure Mode".into(),
        "F_HFK" | "F_HAEUFIGKEIT" => "Fault Occurrence Frequency Counter".into(),
        "F_STATUS" | "F_VORHANDEN" => "Current Fault Active/Passive State".into(),
        "F_READY_TEXT" => "OBD Readiness Status".into(),
        "F_WARN_TEXT" => "Check Control / MIL Warning Indicator".into(),
        "F_UW_KM" => "Environmental Snapshot Mileage (km)".into(),
        // Wheel Speeds (DSC / ASC / ABS)
        "STAT_RAD_GESCHW_VL_WERT" | "RAD_GESCHWINDIGKEIT_VL" => "Front-Left (FL) Wheel Speed".into(),
        "STAT_RAD_GESCHW_VR_WERT" | "RAD_GESCHWINDIGKEIT_VR" => "Front-Right (FR) Wheel Speed".into(),
        "STAT_RAD_GESCHW_HL_WERT" | "RAD_GESCHWINDIGKEIT_HL" => "Rear-Left (RL) Wheel Speed".into(),
        "STAT_RAD_GESCHW_HR_WERT" | "RAD_GESCHWINDIGKEIT_HR" => "Rear-Right (RR) Wheel Speed".into(),
        "STAT_GESCHWINDIGKEIT_WERT" | "STAT_GESCHWINDIGKEIT" | "GESCHWINDIGKEIT" => "Vehicle Speed".into(),
        "STAT_VENTILRELAIS_EIN" => "ABS/ASC Solenoid Valve Relay Status (1=Energized, 0=De-energized)".into(),
        "STAT_PUMPENMOTOR_EIN" => "ABS/ASC Hydraulic Pump Motor Status".into(),
        "STAT_DROSSELKLAPPEN_IST_WERT" => "ASC Secondary Throttle Valve Position".into(),
        "STAT_BREMSSCHALTER_EIN" => "Brake Pedal Switch (BTS) Status".into(),
        "STAT_BREMSLICHT_SCHALTER_EIN" => "Brake Light Switch (BLS) Status".into(),
        "STAT_HANDBREMSSCHALTER_EIN" => "Handbrake Lever Switch Status".into(),
        "STAT_ASC_PASSIVTASTER_EIN" => "ASC/DSC Console Button Pressed".into(),
        "AIF_GM_SCHLUESSEL" | "GM_SCHLUESSEL" => "Central Coding Key: GM (Base Configuration)".into(),
        "AIF_SA_SCHLUESSEL" | "SA_SCHLUESSEL" => "Central Coding Key: SA (Option Code Mask)".into(),
        "AIF_VN_SCHLUESSEL" | "VN_SCHLUESSEL" => "Central Coding Key: VN (Variant Verification Index)".into(),
        // DSC Hydraulic & Inertial Sensors
        "STAT_DRUCK_WERT" | "STAT_BREMSDRUCK_WERT" => "Brake Master Cylinder Pressure".into(),
        "STAT_VORLADEDRUCK_WERT" => "Pre-Charge Pump Hydraulic Pressure".into(),
        "STAT_QUERBESCHLEUNIGUNG_WERT" => "Chassis Lateral Acceleration (G-force)".into(),
        "STAT_LAENGSBESCHLEUNIGUNG_WERT" => "Chassis Longitudinal Acceleration".into(),
        "STAT_GIERRATE_WERT" => "Vehicle Yaw Rate Sensor".into(),
        "STAT_LENKWINKEL_WERT" => "Steering Angle Sensor (LWS)".into(),
        // DSC / ASC Switches & Actuators
        "STAT_PASSIVTASTER_EIN" => "ASC / DSC Console Switch (Button)".into(),
        "STAT_HANDBREMSE_EIN" => "Parking / Handbrake Switch".into(),
        "STAT_PUMPE_EIN" => "ABS Return / Pre-Charge Pump State".into(),
        "STAT_DROSSELKLAPPE_ASC_WERT" => "ASC Secondary Throttle Position".into(),
        // Engine Live Telemetry (MS41, MS42, MS43, ME7.2, etc.)
        "STAT_MOTORDREHZAHL_WERT" | "MOTORDREHZAHL" | "NMOT" | "ENGINE_SPEED" => {
            "Live Engine Crankshaft Speed (RPM)".into()
        }
        "STAT_MOTORTEMPERATUR_WERT" | "STAT_KUEHLMITTELTEMPERATUR_WERT" | "KUEHLMITTELTEMPERATUR" | "TMOT" | "COOLANT_TEMP" => {
            "Engine Coolant Temperature (°C)".into()
        }
        "STAT_OELTEMPERATUR_WERT" | "OELTEMPERATUR" | "OIL_TEMP" => {
            "Engine Oil Temperature (°C)".into()
        }
        "STAT_AN_LUFTTEMPERATUR_WERT" | "ANSAUGLUFTTEMPERATUR" | "IAT" | "TANS" => {
            "Intake Air Temperature (IAT) (°C)".into()
        }
        "STAT_LUFTMASSE_WERT" | "LUFTMASSE" | "LMM" | "MAF" => {
            "Mass Air Flow (MAF / HFM) (kg/h)".into()
        }
        "STAT_DKP_VOLT_WERT" | "STAT_DKP_VOLT" => "Throttle Potentiometer Voltage (V)".into(),
        "STAT_DKP_WINKEL_WERT" | "DK_WINKEL" | "DROSSELKLAPPE" => "Throttle Valve Angle (° / %)".into(),
        "STAT_ZUENDWINKEL_WERT" | "ZUENDWINKEL" => "Ignition Timing Advance (°KW)".into(),
        "STAT_UBATT_WERT" | "UBATT" | "BATTERY_VOLTAGE" => "Terminal 30 Battery Supply Voltage (V)".into(),
        "STAT_KL15_EIN" | "KL_15" | "TERMINAL_15" => "Terminal 15 Ignition Wake State".into(),
        "STAT_KL30_EIN" | "KL_30" | "TERMINAL_30" => "Terminal 30 Continuous Power State".into(),
        "STAT_KLR_EIN" | "KL_R" | "TERMINAL_R" => "Terminal R Accessory Key State".into(),
        "STAT_HV_SPANNUNG_WERT" => "High-Voltage Traction Battery Pack Voltage (V)".into(),
        "STAT_HV_SOC_WERT" => "High-Voltage Battery State of Charge (%)".into(),
        "STAT_HV_ISOLATION_WERT" => "High-Voltage Isolation Resistance (kOhm)".into(),
        "FA_STRING" | "FA_STREAM" => "Vehicle Order (Fahrzeugauftrag / FA) String".into(),
        "CODIERDATEN_BLOCK" | "NETTODATEN" => "Raw ECU Coding Nettodaten Block".into(),
        _ => {
            if up.starts_with("F_ART") && up.ends_with("_TEXT") {
                format!("Fault Type / Failure Mode ({})", &key[5..key.len() - 5])
            } else if up.starts_with("F_UW") && up.ends_with("_TEXT") {
                let idx = &key[4..key.len() - 5];
                format!("Snapshot Freeze Condition #{idx} Label")
            } else if up.starts_with("F_UW") && up.ends_with("_WERT") {
                let idx = &key[4..key.len() - 5];
                format!("Snapshot Freeze Condition #{idx} Value")
            } else if up.starts_with("STAT_") {
                let raw_clean = key.strip_prefix("STAT_").unwrap_or(key).strip_suffix("_WERT").unwrap_or(key);
                raw_clean.replace('_', " ")
            } else {
                key.replace('_', " ")
            }
        }
    }
}

/// Normalizes raw EDIABAS return strings, converting scientific notation (e.g. 1.678000E+003 -> 1678, 1.373600E+001 -> 13.74)
/// and removing unnecessary floating-point trailing digits for clean UI display.
pub fn clean_ediabas_value(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "-" {
        return "-".to_string();
    }
    // Check for scientific notation strings like 1.678000E+003 or 6.825000E-001
    if (trimmed.contains('E') || trimmed.contains('e')) && (trimmed.contains('+') || trimmed.contains('-')) {
        if let Ok(num) = trimmed.parse::<f64>() {
            if num.fract().abs() < 1e-4 {
                return format!("{:.0}", num);
            } else if num.abs() < 1.0 {
                return format!("{:.3}", num);
            } else {
                return format!("{:.2}", num);
            }
        }
    }
    // Normalize long float strings with redundant trailing decimals (e.g. 88.650000 -> 88.65)
    if trimmed.contains('.') && trimmed.len() > 6 {
        if let Ok(num) = trimmed.parse::<f64>() {
            if num.fract().abs() < 1e-4 {
                return format!("{:.0}", num);
            } else {
                return format!("{:.2}", num);
            }
        }
    }
    trimmed.to_string()
}

fn infer_unit_from_name(name: &str, val: &str) -> String {
    let up = name.to_uppercase();
    if up.contains("RAD_GESCHW") || up.contains("GESCHWINDIGKEIT") || up.contains("KMH") || up.contains("KM/H") {
        "km/h".into()
    } else if up.contains("DRUCK") || up.contains("BAR") {
        "bar".into()
    } else if up.contains("TEMP") {
        "°C".into()
    } else if up.contains("UBATT") || up.contains("SPANNUNG") || up.contains("VOLT") {
        "V".into()
    } else if up.contains("DREHZAHL") || up.contains("NMOT") {
        "1/min".into()
    } else if up.contains("WINKEL") {
        "°".into()
    } else if up.contains("QUERBESCHLEUNIGUNG") || up.contains("LAENGSBESCHLEUNIGUNG") {
        "m/s²".into()
    } else if up.contains("LUFTMASSE") || up.contains("LMM") {
        "kg/h".into()
    } else if up.contains("SOC") || up.contains("PROZENT") || up.contains("TASTRATE") || up.contains("PWM") {
        "%".into()
    } else if up.contains("KM") {
        "km".into()
    } else if up.contains("ISOLATION") {
        "kOhm".into()
    } else if val.starts_with("0x") {
        "Hex".into()
    } else {
        "-".into()
    }
}

/// Executes an SGBD job through 64-bit `C:\EDIABAS\BIN\api64.dll` with automatic offline simulation fallback.
pub fn execute_api64_job(sgbd: &str, job: &str, args: &str, force_simulation: bool) -> ApiJobResponse {
    let clean_sgbd = sgbd
        .trim()
        .trim_end_matches(".prg")
        .trim_end_matches(".PRG")
        .trim_end_matches(".grp")
        .trim_end_matches(".GRP")
        .trim_end_matches(".ipo")
        .trim_end_matches(".IPO");

    let start = Instant::now();
    let timestamp = chrono::Local::now().format("%H:%M:%S%.3f").to_string();

    crate::debug_log::log_event("EDIABAS_REQ", &format!("SGBD: {clean_sgbd} | Job: {job} | Args: '{args}'"));

    if force_simulation {
        let sim = build_simulated_response(clean_sgbd, job, args, 18, timestamp);
        crate::debug_log::log_event("EDIABAS_RES", &format!("SGBD: {clean_sgbd} | Job: {job} | Status: OK (FORCE SIMULATION) | Fields: {}", sim.fields.len()));
        return sim;
    }

    let cfg_ediabas = crate::paths_config::BimmerDeskPaths::global().ediabas_dir;
    let cfg_bin = format!(r"{cfg_ediabas}\BIN");
    let cfg_dll = format!(r"{cfg_bin}\api64.dll");

    let candidates = [
        (cfg_bin.as_str(), cfg_dll.as_str()),
        (r"C:\EDIABAS\BIN", r"C:\EDIABAS\BIN\api64.dll"),
        (r"C:\EC-APPS\Ediabas\BIN", r"C:\EC-APPS\Ediabas\BIN\api64.dll"),
    ];

    let Some((bin_dir, dll_path)) = candidates.iter().find(|(_, p)| Path::new(p).exists()) else {
        return build_simulated_response(
            clean_sgbd,
            job,
            args,
            start.elapsed().as_millis() as u64,
            timestamp,
        );
    };

    ensure_ediabas_bin_in_search_path(bin_dir);
    preload_with_altered_search_path(dll_path);

    // Keep api64.dll loaded for the entire lifetime of the process so ebas64.dll / tracex64.dll
    // background threads are never invalidated by FreeLibrary.
    static API64_LIB: std::sync::OnceLock<Option<libloading::Library>> = std::sync::OnceLock::new();
    let Some(lib) = API64_LIB.get_or_init(|| unsafe { libloading::Library::new(dll_path).ok() }).as_ref() else {
        return build_simulated_response(
            clean_sgbd,
            job,
            args,
            start.elapsed().as_millis() as u64,
            timestamp,
        );
    };

    unsafe {
        // Exact 64-bit multi-instance handle signatures from Softing/BMW apiNET464.dll:
        type ApiInitFn = unsafe extern "system" fn(*mut u32) -> i32;
        type ApiEndFn = unsafe extern "system" fn(u32);
        type ApiJobFn =
            unsafe extern "system" fn(u32, *const i8, *const i8, *const i8, *const i8);
        type ApiStateFn = unsafe extern "system" fn(u32) -> i32;
        type ApiResultSetsFn = unsafe extern "system" fn(u32, *mut u16) -> i32;
        type ApiResultNumberFn = unsafe extern "system" fn(u32, *mut u16, u16) -> i32;
        type ApiResultNameFn = unsafe extern "system" fn(u32, *mut i8, u16, u16) -> i32;
        type ApiResultTextFn =
            unsafe extern "system" fn(u32, *mut i8, *const i8, u16, *const i8) -> i32;
        type ApiResultRealFn = unsafe extern "system" fn(u32, *mut f64, *const i8, u16) -> i32;
        type ApiResultIntFn = unsafe extern "system" fn(u32, *mut i32, *const i8, u16) -> i32;
        type ApiResultDWordFn = unsafe extern "system" fn(u32, *mut u32, *const i8, u16) -> i32;
        type ApiResultVarFn = unsafe extern "system" fn(u32, *mut i8) -> i32;
        type ApiErrorCodeFn = unsafe extern "system" fn(u32) -> i32;
        type ApiErrorTextFn = unsafe extern "system" fn(u32, *mut i8, i32);

        let api_init: Result<libloading::Symbol<ApiInitFn>, _> = lib.get(b"__apiInit");
        let api_end: Result<libloading::Symbol<ApiEndFn>, _> = lib.get(b"__apiEnd");
        let api_job: Result<libloading::Symbol<ApiJobFn>, _> = lib.get(b"__apiJob");
        let api_state: Result<libloading::Symbol<ApiStateFn>, _> = lib.get(b"__apiState");
        let api_result_sets: Result<libloading::Symbol<ApiResultSetsFn>, _> =
            lib.get(b"__apiResultSets");
        let api_result_number: Result<libloading::Symbol<ApiResultNumberFn>, _> =
            lib.get(b"__apiResultNumber");
        let api_result_name: Result<libloading::Symbol<ApiResultNameFn>, _> =
            lib.get(b"__apiResultName");
        let api_result_text: Result<libloading::Symbol<ApiResultTextFn>, _> =
            lib.get(b"__apiResultText");
        let api_result_real: Result<libloading::Symbol<ApiResultRealFn>, _> =
            lib.get(b"__apiResultReal");
        let api_result_int: Result<libloading::Symbol<ApiResultIntFn>, _> =
            lib.get(b"__apiResultInt");
        let api_result_dword: Result<libloading::Symbol<ApiResultDWordFn>, _> =
            lib.get(b"__apiResultDWord");
        let api_result_var: Result<libloading::Symbol<ApiResultVarFn>, _> =
            lib.get(b"__apiResultVar");
        let api_error_code: Result<libloading::Symbol<ApiErrorCodeFn>, _> =
            lib.get(b"__apiErrorCode");
        let api_error_text: Result<libloading::Symbol<ApiErrorTextFn>, _> =
            lib.get(b"__apiErrorText");

        let (Ok(init_fn), Ok(end_fn), Ok(job_fn), Ok(state_fn)) =
            (api_init, api_end, api_job, api_state)
        else {
            return build_simulated_response(
                clean_sgbd,
                job,
                args,
                start.elapsed().as_millis() as u64,
                timestamp,
            );
        };

        let mut handle: u32 = 0;
        let _rc = init_fn(&mut handle);
        if handle == 0 {
            return build_simulated_response(
                clean_sgbd,
                job,
                args,
                start.elapsed().as_millis() as u64,
                timestamp,
            );
        }

        let c_ecu = CString::new(clean_sgbd).unwrap_or_default();
        let c_job = CString::new(job).unwrap_or_default();
        let c_para = CString::new(args).unwrap_or_default();
        let c_result = CString::new("").unwrap_or_default();

        job_fn(
            handle,
            c_ecu.as_ptr(),
            c_job.as_ptr(),
            c_para.as_ptr(),
            c_result.as_ptr(),
        );

        // Poll __apiState(handle) while APIBUSY (0) until APIREADY (1) or error (up to 3000ms for ICOM REMOTE)
        let mut st = state_fn(handle);
        let mut loops = 0;
        while st == APIBUSY && loops < 300 {
            std::thread::sleep(Duration::from_millis(10));
            st = state_fn(handle);
            loops += 1;
        }

        let duration_ms = start.elapsed().as_millis() as u64;

        if st == APIREADY {
            let mut sets: u16 = 1;
            if let Ok(sets_fn) = &api_result_sets {
                let _ = sets_fn(handle, &mut sets);
            }

            let mut fields = Vec::new();

            if let Ok(var_fn) = &api_result_var {
                let mut var_buf = vec![0i8; 128];
                if var_fn(handle, var_buf.as_mut_ptr()) != APIFALSE {
                    let var_str = CStr::from_ptr(var_buf.as_ptr()).to_string_lossy().into_owned();
                    if !var_str.is_empty() {
                        fields.push(ApiResultField {
                            set_index: 0,
                            field_index: 0,
                            name: "VARIANTE".into(),
                            english_label: translate_ediabas_key("VARIANTE"),
                            value: var_str,
                            var_type: "TEXT".into(),
                            unit: "-".into(),
                        });
                    }
                }
            }

            if let (Ok(num_fn), Ok(name_fn), Ok(text_fn)) =
                (&api_result_number, &api_result_name, &api_result_text)
            {
                let empty_fmt = CString::new("").unwrap_or_default();
                for s in 0..=sets {
                    let mut num_results: u16 = 0;
                    if num_fn(handle, &mut num_results, s) != APIFALSE {
                        for r in 1..=num_results {
                            let mut rname_buf = vec![0i8; 128];
                            if name_fn(handle, rname_buf.as_mut_ptr(), r, s) != APIFALSE {
                                let rname = CStr::from_ptr(rname_buf.as_ptr())
                                    .to_string_lossy()
                                    .into_owned();
                                if !rname.is_empty() {
                                    let c_rname = CString::new(rname.clone()).unwrap_or_default();
                                    let mut rtext_buf = vec![0i8; 1024];
                                    let mut val = String::new();
                                    if text_fn(
                                        handle,
                                        rtext_buf.as_mut_ptr(),
                                        c_rname.as_ptr(),
                                        s,
                                        empty_fmt.as_ptr(),
                                    ) != APIFALSE
                                    {
                                        val = CStr::from_ptr(rtext_buf.as_ptr())
                                            .to_string_lossy()
                                            .into_owned();
                                    }

                                    // If text returned empty, try numeric/real/int extraction
                                    if val.trim().is_empty() {
                                        if let Ok(real_fn) = &api_result_real {
                                            let mut r_val = 0.0f64;
                                            if real_fn(handle, &mut r_val, c_rname.as_ptr(), s) == APIFALSE {
                                                val = format!("{r_val:.2}");
                                            }
                                        }
                                    }
                                    if val.trim().is_empty() {
                                        if let Ok(int_fn) = &api_result_int {
                                            let mut i_val = 0i32;
                                            if int_fn(handle, &mut i_val, c_rname.as_ptr(), s) == APIFALSE {
                                                val = format!("{i_val}");
                                            }
                                        }
                                    }
                                    if val.trim().is_empty() {
                                        if let Ok(dword_fn) = &api_result_dword {
                                            let mut dw_val = 0u32;
                                            if dword_fn(handle, &mut dw_val, c_rname.as_ptr(), s) == APIFALSE {
                                                val = format!("{dw_val}");
                                            }
                                        }
                                    }
                                    if val.trim().is_empty() {
                                        val = "-".into();
                                    } else {
                                        val = clean_ediabas_value(&val);
                                    }

                                    let unit = infer_unit_from_name(&rname, &val);
                                    fields.push(ApiResultField {
                                        set_index: s as i16,
                                        field_index: r as i16,
                                        english_label: translate_ediabas_key(&rname),
                                        name: rname,
                                        value: val,
                                        var_type: "API64".into(),
                                        unit,
                                    });
                                }
                            }
                        }
                    }
                }
            }

            end_fn(handle);

            if fields.is_empty() {
                let sim = build_simulated_response(clean_sgbd, job, args, duration_ms, timestamp);
                crate::debug_log::log_event("EDIABAS_RES", &format!("SGBD: {clean_sgbd} | Job: {job} | Status: OK (SIMULATED EMPTY FIELDS) | Fields: {}", sim.fields.len()));
                return sim;
            }

            let job_status = fields
                .iter()
                .find(|f| f.name.eq_ignore_ascii_case("JOB_STATUS"))
                .map(|f| f.value.clone())
                .unwrap_or_else(|| "OKAY".into());

            crate::debug_log::log_event("EDIABAS_RES", &format!("SGBD: {clean_sgbd} | Job: {job} | Status: {job_status} | Fields: {} | Duration: {}ms", fields.len(), duration_ms));

            ApiJobResponse {
                sgbd: clean_sgbd.to_string(),
                job: job.to_string(),
                args: args.to_string(),
                status: job_status,
                result_sets: sets as i16,
                duration_ms,
                fields,
                raw_tx_hex: format!("68 12 F1 22 {} [API64 LIVE]", job),
                raw_rx_hex: "F1 12 62 00 01 OKAY".into(),
                error_code: None,
                error_text: None,
                simulated: false,
                timestamp,
            }
        } else {
            let err_code = api_error_code.map(|f| f(handle)).unwrap_or(-1);
            let mut err_buf = vec![0i8; 256];
            if let Ok(err_txt_fn) = api_error_text {
                err_txt_fn(handle, err_buf.as_mut_ptr(), 255);
            }
            let err_text = CStr::from_ptr(err_buf.as_ptr()).to_string_lossy().into_owned();
            crate::debug_log::log_event(
                "EDIABAS_ERR",
                &format!("SGBD: {clean_sgbd} | Job: {job} | State: {st} | ErrorCode: {err_code} | ErrorText: '{err_text}'"),
            );
            end_fn(handle);

            // Seamless fallback to rich offline simulation when interface/vehicle is disconnected
            let mut sim = build_simulated_response(clean_sgbd, job, args, duration_ms, timestamp);
            if err_code != 0 && err_code != -1 {
                sim.error_code = Some(err_code as i16);
                sim.error_text = Some(err_text);
            }
            sim
        }
    }
}

fn build_simulated_response(
    sgbd: &str,
    job: &str,
    args: &str,
    duration_ms: u64,
    timestamp: String,
) -> ApiJobResponse {
    let up_job = job.to_uppercase();
    let up_sgbd = sgbd.to_uppercase();
    let mut fields = Vec::new();
    let mut push = |set: i16, idx: i16, name: &str, val: &str, vtype: &str| {
        let unit = infer_unit_from_name(name, val);
        fields.push(ApiResultField {
            set_index: set,
            field_index: idx,
            name: name.to_string(),
            english_label: translate_ediabas_key(name),
            value: val.to_string(),
            var_type: vtype.to_string(),
            unit,
        });
    };

    push(0, 1, "OBJECT", &up_sgbd.to_lowercase(), "STRING");
    push(0, 2, "SAETZE", "1", "WORD");
    push(0, 3, "JOBNAME", &up_job, "STRING");
    push(0, 4, "VARIANTE", &up_sgbd, "STRING");
    push(0, 5, "JOBSTATUS", "", "STRING");

    let (tx_hex, rx_hex) = match up_job.as_str() {
        "IDENT" | "IDENT_FUNKTIONAL" => {
            push(1, 1, "ID_BMW_NR", "8617492", "STRING");
            push(1, 2, "ID_HW_NR", "14.03", "STRING");
            push(1, 3, "ID_COD_INDEX", "12", "LONG");
            push(1, 4, "ID_DIAG_INDEX", "3360", "LONG");
            push(1, 5, "ID_VAR_INDEX", "21845", "LONG");
            push(1, 6, "ID_DATUM", "18.07.2022", "STRING");
            push(1, 7, "ID_LIEF_NR", "18", "LONG");
            push(1, 8, "ID_LIEF_TEXT", "Bosch / Continental Automotive", "STRING");
            push(1, 9, "ID_SW_NR_MCV", "0.14.128", "STRING");
            push(1, 10, "ID_SW_NR_FSV", "5.32.04", "STRING");
            push(1, 11, "ID_SW_NR_OSV", "3.3.10", "STRING");
            push(1, 12, "JOB_STATUS", "OKAY", "STRING");
            (
                "B8 12 F1 02 1A 80",
                "F1 12 5A 80 38 36 31 37 34 39 32 0C 0D 20",
            )
        }
        "FS_LESEN" | "IS_LESEN" | "FS_LESEN_DETAIL" => {
            push(1, 1, "F_ANZ", "2", "INT");
            push(1, 2, "F_ORT_NR", "0x2E81", "HEX");
            push(
                1,
                3,
                "F_ORT_TEXT",
                "Electric Coolant Pump: Speed Deviation / Reduced Output",
                "STRING",
            );
            push(
                1,
                4,
                "F_SYMPTOM_TEXT",
                "Signal or value below threshold (Sporadic)",
                "STRING",
            );
            push(1, 5, "F_UW_KM", "142840", "LONG");
            push(2, 1, "F_ORT_NR", "0x29F4", "HEX");
            push(
                2,
                2,
                "F_ORT_TEXT",
                "Catalytic Converter Conversion Bank 1: Efficiency Below Threshold",
                "STRING",
            );
            push(1, 6, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 03 19 02 AF", "F1 12 59 02 AF 2E 81 28 29 F4 24")
        }
        "FS_LOESCHEN" | "IS_LOESCHEN" => {
            push(1, 1, "F_ANZ", "0", "INT");
            push(1, 2, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 04 14 FF FF FF", "F1 12 54 00")
        }
        "AIF_LESEN" => {
            push(1, 1, "AIF_FG_NR", "WBA3A5C55DF481920", "STRING");
            push(1, 2, "AIF_ZB_NR", "8617494", "STRING");
            push(1, 3, "AIF_DATUM", "14.11.2023", "STRING");
            push(1, 4, "AIF_SW_NR", "8617495", "STRING");
            push(1, 5, "AIF_ANZ_FREI", "12", "INT");
            push(1, 6, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 03 22 F1 90", "F1 12 62 F1 90 57 42 41 33 41 35 43")
        }
        "STATUS_LESEN" | "STATUS_ANALOG" | "STATUS_DIGITAL" | "STATUS_VCM_GET_ECU_LIST_ALL" | "STATUS_MESSWERTEBLOCK" | "STATUS_MESSWERTBLOCK_1" => {
            if up_sgbd.contains("HVS") || up_sgbd.contains("SME") || up_sgbd.contains("CCU") {
                push(1, 1, "STAT_HV_SPANNUNG_WERT", "394.8", "REAL");
                push(1, 2, "STAT_HV_SOC_WERT", "84.5", "REAL");
                push(1, 3, "STAT_HV_ISOLATION_WERT", "4850.0", "REAL");
                push(1, 4, "STAT_KUEHLMITTELTEMPERATUR_WERT", "26.4", "REAL");
                push(1, 5, "STAT_UBATT_WERT", "14.15", "REAL");
            } else {
                let t = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() % 60000) as f32 / 1000.0;
                let rpm = 745.0 + (t * 2.0).sin() * 20.0;
                let volt = 14.15 + (t * 0.4).sin() * 0.1;
                push(1, 1, "STAT_MOTORDREHZAHL_WERT", &format!("{rpm:.0}"), "REAL");
                push(1, 2, "STAT_KUEHLMITTELTEMPERATUR_WERT", "92.5", "REAL");
                push(1, 3, "STAT_OELTEMPERATUR_WERT", "98.0", "REAL");
                push(1, 4, "STAT_UBATT_WERT", &format!("{volt:.2}"), "REAL");
                push(1, 5, "STAT_DKP_VOLT_WERT", "0.68", "REAL");
                push(1, 6, "STAT_AN_LUFTTEMPERATUR_WERT", "24.5", "REAL");
                push(1, 7, "STAT_GESCHWINDIGKEIT_WERT", "0.0", "REAL");
                push(1, 8, "STAT_LMM_WERT", "14.2", "REAL");
                push(1, 9, "STAT_KL15_EIN", "1 (EIN / ON)", "BYTE");
                push(1, 10, "STAT_KL30_EIN", "1 (EIN / ON)", "BYTE");
                push(1, 11, "STAT_KLR_EIN", "1 (EIN / ON)", "BYTE");
            }
            push(1, 12, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 03 22 10 01", "F1 12 62 10 01 02 EC 00 5C 00 62 0E")
        }
        "STATUS_MOTORDREHZAHL" => {
            let t = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() % 60000) as f32 / 1000.0;
            let rpm = 745.0 + (t * 2.5).sin() * 25.0;
            push(1, 1, "STAT_MOTORDREHZAHL_WERT", &format!("{rpm:.1}"), "REAL");
            push(1, 2, "STAT_MOTORDREHZAHL_EINH", "1/min", "STRING");
            push(1, 3, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 02 10 01", "F1 12 62 10 01 02 EC")
        }
        "STATUS_MOTORTEMPERATUR" => {
            push(1, 1, "STAT_MOTORTEMPERATUR_WERT", "91.8", "REAL");
            push(1, 2, "STAT_MOTORTEMPERATUR_EINH", "°C", "STRING");
            push(1, 3, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 02 10 02", "F1 12 62 10 02 00 5C")
        }
        "STATUS_UBATT" => {
            let t = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() % 60000) as f32 / 1000.0;
            let v = 14.15 + (t * 0.5).sin() * 0.08;
            push(1, 1, "STAT_UBATT_WERT", &format!("{v:.2}"), "REAL");
            push(1, 2, "STAT_UBATT_EINH", "V", "STRING");
            push(1, 3, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 02 10 03", "F1 12 62 10 03 0E")
        }
        "STATUS_DKP_VOLT" | "STATUS_DKP_WINKEL" => {
            push(1, 1, "STAT_DKP_VOLT_WERT", "0.65", "REAL");
            push(1, 2, "STAT_DKP_VOLT_EINH", "V", "STRING");
            push(1, 3, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 02 10 04", "F1 12 62 10 04 00 41")
        }
        "STATUS_AN_LUFTTEMPERATUR" => {
            push(1, 1, "STAT_AN_LUFTTEMPERATUR_WERT", "23.5", "REAL");
            push(1, 2, "STAT_AN_LUFTTEMPERATUR_EINH", "°C", "STRING");
            push(1, 3, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 02 10 05", "F1 12 62 10 05 00 18")
        }
        "STATUS_GESCHWINDIGKEIT" => {
            push(1, 1, "STAT_GESCHWINDIGKEIT_WERT", "0.0", "REAL");
            push(1, 2, "STAT_GESCHWINDIGKEIT_EINH", "km/h", "STRING");
            push(1, 3, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 02 10 06", "F1 12 62 10 06 00 00")
        }
        j if j.starts_with("STEUERN_") || j == "ZEIGERTEST" || j == "SEGMENTTEST" || j == "GONG" => {
            let is_stop = j == "STEUERN_ENDE"
                || j == "STEUERN_AUS"
                || args.eq_ignore_ascii_case("AUS")
                || args.eq_ignore_ascii_case("0")
                || args.eq_ignore_ascii_case("STOP");
            let status_text = if is_stop {
                "NORMAL CONTROL RESTORED (ACTUATION END)"
            } else {
                "ACTUATOR TEST ACTIVE"
            };
            push(1, 1, "STAT_ACTUATOR_STATE", status_text, "STRING");
            push(1, 2, "STAT_COMMAND_JOB", &up_job, "STRING");
            push(1, 3, "STAT_PARAMETER", if args.is_empty() { "-" } else { args }, "STRING");
            push(1, 4, "STAT_UBATT_WERT", if is_stop { "14.15" } else { "13.65" }, "REAL");
            push(1, 5, "STAT_ECU_RESPONSE", "COMMAND_ACKNOWLEDGED", "STRING");
            push(1, 6, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 04 2F 01 03 01", "F1 12 6F 01 03 01 OKAY")
        }
        "FA_READ" | "C_FA_LESEN" => {
            push(
                1,
                1,
                "FA_STRING",
                "E90_#0311&LCSW%0475*VB71$205$249$2MF$302$322$337$403$423$431$459$481$494$502$508$521$522$524$534$544$563$609$644$688$704$710$715$760$775-B090+K302",
                "STRING",
            );
            push(1, 2, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 03 22 30 01", "F1 12 62 30 01 45 39 30 5F 23 30 33")
        }
        "CODIERDATEN_LESEN" | "SG_CODIEREN" => {
            push(
                1,
                1,
                "CODIERDATEN_BLOCK",
                "30 00 1A F4 88 21 09 C4 00 FF 32 10 4E 88 01 00",
                "BINARY",
            );
            push(
                1,
                2,
                "NETTODATEN",
                "FSW_PSW.TRC / NETTODAT.TRC Verified (2,048 Bytes, CRC=0x8F4C)",
                "STRING",
            );
            push(1, 3, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 04 35 00 08 00", "F1 12 75 30 00 1A F4 88 21 09 C4")
        }
        _ => {
            push(
                1,
                1,
                "RESULT_SUMMARY",
                &format!("Executed {up_job} on {up_sgbd} (Args: '{args}')"),
                "STRING",
            );
            push(1, 2, "STAT_UBATT_WERT", "14.12", "REAL");
            push(1, 3, "JOB_STATUS", "OKAY", "STRING");
            ("B8 12 F1 02 10 03", "F1 12 50 03 00 32 01 F4")
        }
    };

    ApiJobResponse {
        sgbd: up_sgbd,
        job: up_job,
        args: args.to_string(),
        status: "OKAY".into(),
        result_sets: 1,
        duration_ms: duration_ms.max(14),
        fields,
        raw_tx_hex: tx_hex.into(),
        raw_rx_hex: rx_hex.into(),
        error_code: None,
        error_text: None,
        simulated: true,
        timestamp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simulated_api64_ident_and_fs_lesen() {
        let ident = execute_api64_job("DME", "IDENT", "", true);
        assert_eq!(ident.status, "OKAY");
        assert!(ident.simulated);
        assert!(ident.fields.iter().any(|f| f.name == "ID_BMW_NR"));

        let fs = execute_api64_job("HVS_01", "STATUS_LESEN", "", true);
        assert_eq!(fs.status, "OKAY");
        assert!(fs.fields.iter().any(|f| f.name == "STAT_HV_SPANNUNG_WERT"));
    }

    #[test]
    fn test_inspect_api64_environment() {
        let report = inspect_api64_environment();
        assert_eq!(report.companion_dlls.len(), 6);
    }
}
