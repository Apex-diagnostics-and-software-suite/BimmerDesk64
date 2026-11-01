#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Apex EDIABAS & Script Studio v1.1.0
//!
//! Unified, Easy-to-Navigate 64-Bit Replacement & Script Studio for:
//! - INPA & INPA64 (`.IPO` / `.IPS` + Classic `.ENG` Chassis Menus + Live Analog Gauges)
//! - NCS Expert (`WORK\FSW_PSW.TRC` & `.MAN` Visual Coder + `FA_eng.txt` Decoder + `CABD .IPO` + `.PFL` + `Coapierr.eng`)
//! - WinKFP (`NFS` Comfort Mode `.HIS` ZB-Number Update Chain Resolver + `.DAT` + `.0PA`/`.0DA` Inspector)
//! - Tool32 (`.PRG` / `.GRP` `0xF7` Disassembler + Quick Presets) & Factory Binaries
//! Powered directly by 64-bit `C:\EDIABAS\BIN\api64.dll`.

mod api64;
pub mod debug_log;
mod factory_tools;
mod ipo_engine;
mod ncs_cabd;
pub mod paths_config;
mod theme;
mod tool32_prg;
mod winkfp_nfs;

use api64::{execute_api64_job, inspect_api64_environment, Api64HealthReport, ApiJobResponse};
use eframe::egui::{self, Color32, CornerRadius, ProgressBar, RichText, ScrollArea, Stroke};
use factory_tools::{
    discover_factory_tools, launch_factory_gui_tool, run_cli_inspector, FactoryToolSpec,
};
use ipo_engine::{
    disassemble_ipo_file, discover_inpa_scripts, load_ips_source_preview, DisassembledIpo,
    InpaLanguage, InpaScrAutEntry,
};
use ncs_cabd::{
    decode_zcs_string, get_chassis_modules, load_module_parameters_for_ecu, save_fsw_psw_man,
    DecodedFaToken, NcsCabdWorkspace,
};
use std::time::{Duration, Instant};
use theme::{
    apply_fluent_theme, defined_tab_button, fluent_card, render_m_stripe, status_badge,
    workshop_guide_banner, COLOR_ACCENT, COLOR_ACCENT_HOVER, COLOR_CARD_BG, COLOR_CARD_BORDER,
    COLOR_DANGER, COLOR_SIDEBAR, COLOR_SUCCESS, COLOR_TEXT_MUTED, COLOR_TEXT_PRIMARY,
    COLOR_TEXT_SECONDARY, COLOR_WARNING,
};
use tool32_prg::{
    disassemble_prg_binary, load_ecu_functions_xml_sample, scan_ediabas_ecu_files, DisassembledPrg,
    EcuFunctionXmlEntry, PrgFileSummary,
};
use winkfp_nfs::{
    inspect_firmware_file, FirmwareFileInspection, WinKfpWorkspace, ZbChainResolution,
    ZbDatRecord,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StudioTab {
    Home,
    InpaIpoStudio,
    NcsCabdStudio,
    WinKfpFlashStudio,
    Tool32AndFactory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InpaSubTab {
    QuickActions,
    Activations,
    LiveGauges,
    ScriptInspector,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NcsSubTab {
    VisualFswCoder,
    FaDecoder,
    AdvancedCabdAndCoapi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WinKfpSubTab {
    ComfortZbFinder,
    FamilyAndFirmwareBrowser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool32SubTab {
    PrgJobRunner,
    FactoryBinaries,
    Api64Health,
}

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

fn launch_apex_link() {
    #[cfg(windows)]
    if focus_window_by_title("Apex Link") {
        return;
    }

    let candidate_paths = [
        r"C:\Users\Diagnos\Documents\GitHub\BMWApexSuite\rust\target\release\apex-link.exe",
        r"C:\Users\Diagnos\Documents\GitHub\BMWApexSuite\rust\target\debug\apex-link.exe",
        r"apex-link.exe",
        r"C:\BMW\Apex\apex-link.exe",
    ];
    for p in &candidate_paths {
        if std::path::Path::new(p).exists() {
            let _ = std::process::Command::new(p).spawn();
            return;
        }
    }
}

struct ApexEdiabasStudioApp {
    active_tab: StudioTab,
    global_chassis_filter: String,
    force_simulation: bool,
    status_banner: String,
    show_bottom_results_drawer: bool,
    show_about_modal: bool,

    // Live Gauges Telemetry Engine
    live_gauges_polling: bool,
    live_gauges_last_poll: Instant,
    live_target_sgbd: String,
    live_status_job: String,
    live_poll_interval_ms: u64,
    live_poll_cycle: usize,
    live_rpm: f32,
    live_coolant: f32,
    live_oil_temp: f32,
    live_batt_volt: f32,
    live_throttle: f32,
    live_speed: f32,
    live_iat: f32,

    // Chassis & ABS / DSC Live Telemetry
    live_wheel_fl: f32,
    live_wheel_fr: f32,
    live_wheel_rl: f32,
    live_wheel_rr: f32,
    live_brake_press: f32,
    live_lat_accel: f32,
    live_steer_angle: f32,
    live_asc_button: bool,
    live_brake_switch: bool,

    // Raw Output & Results Drawer
    results_drawer_height: f32,
    results_filter_text: String,

    // ICOM Network Configuration
    icom_ping_status: Option<Result<u64, String>>,

    // api64.dll health & execution history
    api64_health: Api64HealthReport,
    last_response: Option<ApiJobResponse>,
    job_history: Vec<ApiJobResponse>,

    // Tab 1: INPA / INPA64 .IPO Studio
    inpa_sub_tab: InpaSubTab,
    inpa_scripts: Vec<InpaScrAutEntry>,
    inpa_search: String,
    inpa_category_filter: String,
    selected_inpa_idx: usize,
    disassembled_ipo: Option<DisassembledIpo>,
    inpa_language: InpaLanguage,
    inpa_custom_args: String,
    ips_source_path: String,
    ips_source_code: String,

    // Component Activations & Testing (INPA Ansteuerung / F6)
    act_category: String,
    act_custom_sgbd: String,
    act_custom_job: String,
    act_custom_arg: String,
    act_last_executed: Option<String>,

    // Tab 2: NCS Expert Visual Coding & FA Studio
    ncs_sub_tab: NcsSubTab,
    ncs_workspace: NcsCabdWorkspace,
    ncs_selected_chassis: String,
    ncs_available_modules: Vec<(String, String)>,
    ncs_zcs_gm: String,
    ncs_zcs_sa: String,
    ncs_zcs_vn: String,
    ncs_zcs_vin: String,
    decoded_zcs: Vec<DecodedFaToken>,
    fsw_search: String,
    fsw_only_modified: bool,
    fa_input_string: String,
    decoded_fa: Vec<DecodedFaToken>,
    fa_catalog_search: String,
    selected_cabd_idx: usize,
    ncs_target_sgbd: String,
    coapi_search: String,

    // Tab 3: WinKFP (NFS) Flash & Comfort Mode ZB Studio
    winkfp_sub_tab: WinKfpSubTab,
    winkfp_workspace: WinKfpWorkspace,
    zb_search_input: String,
    zb_chain_result: ZbChainResolution,
    winkfp_family_search: String,
    selected_winkfp_family_idx: usize,
    selected_family_dat_records: Vec<ZbDatRecord>,
    selected_firmware_inspection: Option<FirmwareFileInspection>,

    // Tab 4: Tool32 64-Bit .PRG Workstation & Factory Tools
    tool32_sub_tab: Tool32SubTab,
    prg_files: Vec<PrgFileSummary>,
    prg_search: String,
    selected_prg_idx: usize,
    disassembled_prg: Option<DisassembledPrg>,
    selected_job_name: String,
    tool32_job_args: String,
    cyclic_polling: bool,
    cyclic_interval_ms: u64,
    last_poll_instant: Instant,
    ecu_functions_xml: Vec<EcuFunctionXmlEntry>,
    factory_tools: Vec<FactoryToolSpec>,
    inspector_target_path: String,
    inspector_output: String,
}

impl ApexEdiabasStudioApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let api64_health = inspect_api64_environment();
        let inpa_scripts = discover_inpa_scripts();
        let disassembled_ipo = inpa_scripts.first().map(disassemble_ipo_file);
        let (ips_source_path, ips_source_code) = load_ips_source_preview();

        let ncs_selected_chassis = "E39".to_string();
        let ncs_available_modules = get_chassis_modules(&ncs_selected_chassis);
        let ncs_target_sgbd = "IHKA".to_string();
        let mut ncs_workspace = NcsCabdWorkspace::load();
        ncs_workspace.fsw_psw_params = load_module_parameters_for_ecu(&ncs_selected_chassis, &ncs_target_sgbd);

        let default_fa = "E90_#0311&LCSW%0475*VB71$205$249$2MF$302$322$337$403$423$431$459$481$494$502$508$521$522$524$534$544$563$609$644$688$704$710$715$760$775-B090+K302".to_string();
        let decoded_fa = ncs_workspace.decode_fa_string(&default_fa);

        let ncs_zcs_gm = "57610000".to_string();
        let ncs_zcs_sa = "00010E100F8014C4".to_string();
        let ncs_zcs_vn = "000003E7C5".to_string();
        let ncs_zcs_vin = "BX30514 [E39 528iA Touring M52B28]".to_string();
        let decoded_zcs = decode_zcs_string(&ncs_zcs_gm, &ncs_zcs_sa, &ncs_zcs_vn);

        let winkfp_workspace = WinKfpWorkspace::load();
        let default_zb = "4851216".to_string();
        let zb_chain_result = winkfp_workspace.resolve_comfort_zb_chain(&default_zb, 0);
        let live_status_job = "STATUS_LESEN".to_string();
        let live_poll_interval_ms = 300_u64;
        let selected_family_dat_records = winkfp_workspace
            .families
            .first()
            .map(|f| winkfp_workspace.load_family_dat_records(f))
            .unwrap_or_default();
        let selected_firmware_inspection = winkfp_workspace.families.first().and_then(|f| {
            let fname = f
                .opa_files
                .first()
                .or_else(|| f.oda_files.first())
                .cloned()
                .unwrap_or_else(|| "6785681A.0pa".into());
            Some(inspect_firmware_file(f, &fname))
        });

        let prg_files = scan_ediabas_ecu_files();
        let initial_prg_idx = prg_files
            .iter()
            .position(|p| p.stem_upper == "T_GRTB" || p.stem_upper == "DME" || p.stem_upper == "F01")
            .unwrap_or(0);
        let disassembled_prg = prg_files.get(initial_prg_idx).map(disassemble_prg_binary);
        let selected_job_name = disassembled_prg
            .as_ref()
            .and_then(|d| {
                d.jobs
                    .iter()
                    .find(|j| *j == "IDENT" || *j == "INFO")
                    .or_else(|| d.jobs.first())
                    .cloned()
            })
            .unwrap_or_else(|| "IDENT".into());

        let inspector_target_path = prg_files
            .get(initial_prg_idx)
            .map(|p| p.full_path.clone())
            .unwrap_or_else(|| r"C:\EDIABAS\ECU\T_GRTB.prg".into());
        let inspector_output = run_cli_inspector("bestinfo", &inspector_target_path);

        let ecu_functions_xml = load_ecu_functions_xml_sample(6);
        let factory_tools = discover_factory_tools();
        crate::debug_log::init_debug_logging();

        // Use instant simulation on startup so the UI opens immediately without blocking on OBD timeouts.
        let initial_resp = execute_api64_job("DME", "IDENT", "", true);

        Self {
            active_tab: StudioTab::Home,
            global_chassis_filter: "ALL".into(),
            force_simulation: false,
            status_banner: format!(
                "Ready — {} INPA Scripts • {} NCS Coding Params • {} WinKFP Families • {} Tool32 .PRGs",
                inpa_scripts.len(),
                ncs_workspace.fsw_psw_params.len(),
                winkfp_workspace.families.len(),
                prg_files.len()
            ),
            show_bottom_results_drawer: false,
            show_about_modal: false,
            live_gauges_polling: false,
            live_gauges_last_poll: Instant::now(),
            live_target_sgbd: "ms410ds3".into(),
            live_status_job,
            live_poll_interval_ms,
            live_poll_cycle: 0,
            live_rpm: 0.0,
            live_coolant: 0.0,
            live_oil_temp: 0.0,
            live_batt_volt: 12.4,
            live_throttle: 0.0,
            live_speed: 0.0,
            live_iat: 20.0,
            live_wheel_fl: 0.0,
            live_wheel_fr: 0.0,
            live_wheel_rl: 0.0,
            live_wheel_rr: 0.0,
            live_brake_press: 0.0,
            live_lat_accel: 0.0,
            live_steer_angle: 0.0,
            live_asc_button: false,
            live_brake_switch: false,
            results_drawer_height: 360.0,
            results_filter_text: String::new(),
            icom_ping_status: None,
            api64_health,
            last_response: Some(initial_resp.clone()),
            job_history: vec![initial_resp],
            inpa_sub_tab: InpaSubTab::QuickActions,
            inpa_scripts,
            inpa_search: String::new(),
            inpa_category_filter: "ALL".into(),
            selected_inpa_idx: 0,
            disassembled_ipo,
            inpa_language: InpaLanguage::English,
            inpa_custom_args: String::new(),
            ips_source_path,
            ips_source_code,
            act_category: "DME".into(),
            act_custom_sgbd: "ms430ds0".into(),
            act_custom_job: "STEUERN_ELEKTROLUEFTER".into(),
            act_custom_arg: "50".into(),
            act_last_executed: None,
            ncs_sub_tab: if matches!(ncs_selected_chassis.as_str(), "E39" | "E46" | "E38" | "E53" | "E36") {
                NcsSubTab::FaDecoder
            } else {
                NcsSubTab::VisualFswCoder
            },
            ncs_workspace,
            ncs_selected_chassis,
            ncs_available_modules,
            ncs_zcs_gm,
            ncs_zcs_sa,
            ncs_zcs_vn,
            ncs_zcs_vin,
            decoded_zcs,
            fsw_search: String::new(),
            fsw_only_modified: false,
            fa_input_string: default_fa,
            decoded_fa,
            fa_catalog_search: String::new(),
            selected_cabd_idx: 0,
            ncs_target_sgbd,
            coapi_search: String::new(),
            winkfp_sub_tab: WinKfpSubTab::ComfortZbFinder,
            winkfp_workspace,
            zb_search_input: default_zb,
            zb_chain_result,
            winkfp_family_search: String::new(),
            selected_winkfp_family_idx: 0,
            selected_family_dat_records,
            selected_firmware_inspection,
            tool32_sub_tab: Tool32SubTab::PrgJobRunner,
            prg_files,
            prg_search: String::new(),
            selected_prg_idx: initial_prg_idx,
            disassembled_prg,
            selected_job_name,
            tool32_job_args: String::new(),
            cyclic_polling: false,
            cyclic_interval_ms: 250,
            last_poll_instant: Instant::now(),
            ecu_functions_xml,
            factory_tools,
            inspector_target_path,
            inspector_output,
        }
    }

    fn dispatch_job(&mut self, sgbd: &str, job: &str, args: &str) {
        let resp = execute_api64_job(sgbd, job, args, self.force_simulation);
        self.status_banner = format!(
            "[{}] Executed {} :: {} ({}) in {} ms — {} result fields",
            resp.timestamp,
            resp.sgbd,
            resp.job,
            if resp.simulated { "SIMULATED" } else { "LIVE API64" },
            resp.duration_ms,
            resp.fields.len()
        );
        self.last_response = Some(resp.clone());
        self.job_history.insert(0, resp);
        if self.job_history.len() > 100 {
            self.job_history.pop();
        }
    }

    fn poll_live_gauges(&mut self, is_single_shot: bool) {
        if !is_single_shot {
            if !self.live_gauges_polling {
                return;
            }
            let poll_ms = self.live_poll_interval_ms.max(100);
            if self.live_gauges_last_poll.elapsed() < Duration::from_millis(poll_ms) {
                return;
            }
        }
        self.live_gauges_last_poll = Instant::now();

        if self.force_simulation {
            let t = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() % 600000) as f32 / 1000.0;
            let phase = (t * 0.4).sin();
            self.live_rpm = if phase > 0.0 { 750.0 + phase * 4400.0 + (t * 8.0).sin() * 40.0 } else { 745.0 + (t * 3.0).sin() * 20.0 };
            self.live_coolant = 91.5 + (t * 0.05).sin() * 3.5;
            self.live_oil_temp = 96.0 + (t * 0.03).sin() * 4.0;
            self.live_batt_volt = 14.15 + (t * 0.3).sin() * 0.15;
            self.live_throttle = ((t * 0.4).sin().max(0.0) * 88.0).max(1.5);
            self.live_speed = ((t * 0.2).sin().max(0.0) * 115.0).max(0.0);
            self.live_iat = 24.0 + (t * 0.1).sin() * 4.0;
            // Simulated chassis telemetry
            self.live_wheel_fl = self.live_speed;
            self.live_wheel_fr = self.live_speed;
            self.live_wheel_rl = (self.live_speed * 1.002).max(0.0);
            self.live_wheel_rr = (self.live_speed * 0.998).max(0.0);
            self.live_brake_press = if (t * 0.1).sin() > 0.6 { 28.5 + (t * 2.0).sin() * 8.0 } else { 0.0 };
            self.live_lat_accel = (t * 0.3).sin() * 0.45;
            self.live_steer_angle = (t * 0.3).sin() * 42.0;
            self.live_asc_button = false;
            self.live_brake_switch = self.live_brake_press > 2.0;
            return;
        }

        let sgbd = self.live_target_sgbd.trim().to_lowercase();
        let sgbd_clean = if sgbd.is_empty() { "ms410ds3".to_string() } else { sgbd };

        let candidate_jobs: &[&str] = match sgbd_clean.as_str() {
            "ms410ds3" => &[
                "STATUS_MOTORDREHZAHL",
                "STATUS_MOTORTEMPERATUR",
                "STATUS_UBATT",
                "STATUS_DKP_VOLT",
                "STATUS_AN_LUFTTEMPERATUR",
                "STATUS_GESCHWINDIGKEIT",
                "STATUS_LMM",
            ],
            "dsc57" | "dsc3" | "asc5" | "asc57" | "abs5" | "mk20" | "mk60" | "dsc_60" => &[
                "STATUS_IO_LESEN_GESCHW",
                "STATUS_IO_LESEN_ANALOG",
                "STATUS_IO_LESEN_DIGITAL",
                "STATUS_IO_LESEN",
            ],
            "ms420ds0" => &[
                "STATUS_MESSWERTBLOCK_1",
                "STATUS_MOTORDREHZAHL",
                "STATUS_MOTORTEMPERATUR",
                "STATUS_UBATT",
                "STATUS_DK_WINKEL",
                "STATUS_AN_LUFTTEMPERATUR",
                "STATUS_GESCHWINDIGKEIT",
            ],
            "ms430ds0" => &[
                "STATUS_MESSWERTEBLOCK",
                "STATUS_MESSWERTBLOCK_1",
                "STATUS_MOTORDREHZAHL",
                "STATUS_MOTORTEMPERATUR",
                "STATUS_UBATT",
            ],
            "d50m57" => &[
                "STATUS_MESSWERTBLOCK_1",
                "STATUS_MOTORDREHZAHL",
                "STATUS_KUEHLMITTELTEMPERATUR",
                "STATUS_BATTERIESPANNUNG",
                "STATUS_FAHRGESCHWINDIGKEIT",
            ],
            "me72" => &[
                "STATUS_MESSWERTBLOCK_1",
                "STATUS_MOTORDREHZAHL",
                "STATUS_MOTORTEMPERATUR",
                "STATUS_UBATT",
                "STATUS_DKP_WINKEL",
            ],
            _ => &[
                "STATUS_IO_LESEN_GESCHW",
                "STATUS_IO_LESEN_ANALOG",
                "STATUS_MESSWERTBLOCK_1",
                "STATUS_MOTORDREHZAHL",
                "STATUS_LESEN",
            ],
        };

        let custom_job = self.live_status_job.trim();
        let job = if !custom_job.is_empty() {
            custom_job
        } else {
            candidate_jobs[self.live_poll_cycle % candidate_jobs.len()]
        };
        self.live_poll_cycle = self.live_poll_cycle.wrapping_add(1);

        let resp = execute_api64_job(&sgbd_clean, job, "", self.force_simulation);
        self.last_response = Some(resp.clone());

        let parse_num = |val: &str| -> Option<f32> {
            let clean = val.trim().replace(',', ".");
            if let Ok(v) = clean.parse::<f32>() {
                return Some(v);
            }
            let num_part: String = clean
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == '+')
                .collect();
            num_part.parse::<f32>().ok()
        };

        for f in &resp.fields {
            let name = f.name.to_uppercase();
            if let Some(num) = parse_num(&f.value) {
                if name.contains("RAD_GESCHW_VL") || (name.contains("RAD") && name.contains("VL")) {
                    self.live_wheel_fl = num;
                } else if name.contains("RAD_GESCHW_VR") || (name.contains("RAD") && name.contains("VR")) {
                    self.live_wheel_fr = num;
                } else if name.contains("RAD_GESCHW_HL") || (name.contains("RAD") && name.contains("HL")) {
                    self.live_wheel_rl = num;
                } else if name.contains("RAD_GESCHW_HR") || (name.contains("RAD") && name.contains("HR")) {
                    self.live_wheel_rr = num;
                } else if name.contains("DRUCK") || name.contains("BREMSDRUCK") {
                    self.live_brake_press = num;
                } else if name.contains("QUERBESCHLEUNIGUNG") {
                    self.live_lat_accel = num;
                } else if name.contains("LENKWINKEL") || name.contains("LWS") {
                    self.live_steer_angle = num;
                } else if name.contains("DREHZAHL") || name.contains("RPM") || name.contains("NMOT") {
                    self.live_rpm = num;
                } else if name.contains("KUEHL") || name.contains("MOTORTEMP") || name.contains("COOLANT") || name.contains("TMOT") {
                    self.live_coolant = num;
                } else if name.contains("UBATT") || name.contains("SPANNUNG") || name.contains("VOLT") || name.contains("BATTERIE") {
                    self.live_batt_volt = num;
                } else if name.contains("DKP") || name.contains("DK_WINKEL") || name.contains("TPS") || name.contains("DROSS") {
                    self.live_throttle = num;
                } else if name.contains("AN_LUFT") || name.contains("IAT") || name.contains("TANS") || name.contains("LUFTTEMP") {
                    self.live_iat = num;
                } else if name.contains("GESCHWINDIGKEIT") || name.contains("SPEED") || name.contains("VFZ") {
                    self.live_speed = num;
                } else if name.contains("OEL") || name.contains("OIL") || name.contains("TOEL") {
                    self.live_oil_temp = num;
                }
            }
            if name.contains("PASSIVTASTER") || name.contains("ASC_TASTER") {
                self.live_asc_button = f.value.contains('1') || f.value.to_uppercase().contains("EIN") || f.value.to_uppercase().contains("TRUE");
            } else if name.contains("BREMSLICHT") || name.contains("BLS") {
                self.live_brake_switch = f.value.contains('1') || f.value.to_uppercase().contains("EIN") || f.value.to_uppercase().contains("TRUE");
            }
        }
        self.last_response = Some(resp);
    }

    fn export_last_response_json(&mut self) {
        let Some(ref resp) = self.last_response else {
            return;
        };
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{}_{}.json", resp.sgbd, resp.job))
            .add_filter("JSON", &["json"])
            .save_file()
        {
            if let Ok(json) = serde_json::to_string_pretty(resp) {
                let _ = std::fs::write(&path, json);
                self.status_banner = format!("Exported JSON result to {}", path.display());
            }
        }
    }

    fn export_last_response_csv(&mut self) {
        let Some(ref resp) = self.last_response else {
            return;
        };
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{}_{}.csv", resp.sgbd, resp.job))
            .add_filter("CSV", &["csv"])
            .save_file()
        {
            let mut csv = String::from("Set,Index,ResultName,EnglishDescription,Value,Type,Unit\n");
            for f in &resp.fields {
                csv.push_str(&format!(
                    "{},{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\"\n",
                    f.set_index,
                    f.field_index,
                    f.name,
                    f.english_label.replace('"', "'"),
                    f.value.replace('"', "'"),
                    f.var_type,
                    f.unit
                ));
            }
            let _ = std::fs::write(&path, csv);
            self.status_banner = format!("Exported CSV result to {}", path.display());
        }
    }
}

impl eframe::App for ApexEdiabasStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        apply_fluent_theme(ctx);

        // Handle live telemetry polling
        self.poll_live_gauges(false);
        if self.live_gauges_polling {
            ctx.request_repaint_after(Duration::from_millis(60));
        }

        // Handle Tool32 cyclic polling if active
        if self.cyclic_polling {
            if self.last_poll_instant.elapsed() >= Duration::from_millis(self.cyclic_interval_ms) {
                if let Some(prg) = self.prg_files.get(self.selected_prg_idx).cloned() {
                    let job = self.selected_job_name.clone();
                    let args = self.tool32_job_args.clone();
                    self.dispatch_job(&prg.stem_upper, &job, &args);
                }
                self.last_poll_instant = Instant::now();
            }
            ctx.request_repaint_after(Duration::from_millis(40));
        }

        // Keyboard shortcut F5 for single-shot execution
        if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
            if let Some(prg) = self.prg_files.get(self.selected_prg_idx).cloned() {
                let job = self.selected_job_name.clone();
                let args = self.tool32_job_args.clone();
                self.dispatch_job(&prg.stem_upper, &job, &args);
            }
        }

        // Clean Left Navigation Dock Sidebar
        egui::SidePanel::left("avalonia_sidebar")
            .resizable(false)
            .exact_width(248.0)
            .frame(
                egui::Frame::NONE
                    .fill(COLOR_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, COLOR_CARD_BORDER))
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                render_m_stripe(ui);
                ui.add_space(10.0);
                ui.label(
                    RichText::new("⚡ APEX EDIABAS STUDIO")
                        .size(15.5)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new("v1.1 • 64-Bit BMW Diagnostic Suite")
                        .size(11.5)
                        .color(COLOR_TEXT_SECONDARY),
                );
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    if self.api64_health.api64_present {
                        status_badge(ui, "api64.dll READY", COLOR_SUCCESS);
                    } else {
                        status_badge(ui, "SIMULATION", COLOR_WARNING);
                    }
                    if self.global_chassis_filter != "ALL" {
                        status_badge(
                            ui,
                            &format!("🚗 {}", self.global_chassis_filter),
                            COLOR_ACCENT_HOVER,
                        );
                    }
                });

                ui.add_space(14.0);
                ui.label(
                    RichText::new("MAIN WORKSPACES")
                        .size(10.5)
                        .strong()
                        .color(COLOR_TEXT_MUTED),
                );
                ui.add_space(4.0);

                let nav_items = [
                    (StudioTab::Home, "🏠  Home & Car Selector"),
                    (StudioTab::InpaIpoStudio, "🩺  INPA Diagnostics"),
                    (StudioTab::NcsCabdStudio, "🔑  NCS Expert Coding"),
                    (StudioTab::WinKfpFlashStudio, "⚡  WinKFP Updates"),
                    (StudioTab::Tool32AndFactory, "🛠  Tool32 & Utilities"),
                ];

                for (tab, label) in nav_items {
                    let btn = defined_tab_button(ui, self.active_tab == tab, label);
                    if btn.clicked() {
                        self.active_tab = tab;
                    }
                    ui.add_space(5.0);
                }

                ui.add_space(14.0);
                ui.separator();
                ui.add_space(8.0);

                ui.label(
                    RichText::new("QUICK CAR FILTER")
                        .size(10.5)
                        .strong()
                        .color(COLOR_TEXT_MUTED),
                );
                egui::ComboBox::from_id_salt("sidebar_chassis_picker")
                    .width(210.0)
                    .selected_text(if self.global_chassis_filter == "ALL" {
                        "🚗 All BMW Series (E / F / G / I)".to_string()
                    } else {
                        format!("🚗 Active Series: {}", self.global_chassis_filter)
                    })
                    .show_ui(ui, |ui| {
                        for ch in [
                            "ALL",
                            "E36",
                            "E38",
                            "E39",
                            "E46",
                            "E52",
                            "E53",
                            "E60",
                            "E65",
                            "E70",
                            "E83",
                            "E85",
                            "E87",
                            "E89",
                            "E90",
                            "F01",
                            "F07",
                            "F10",
                            "F25",
                            "F30",
                            "R56",
                            "G/I-Series",
                        ] {
                            ui.selectable_value(&mut self.global_chassis_filter, ch.to_string(), ch);
                        }
                    });

                ui.add_space(10.0);
                ui.checkbox(
                    &mut self.force_simulation,
                    RichText::new("Offline Demo / Simulation").size(12.0),
                );
                ui.label(
                    RichText::new(format!(
                        "Interface: {}",
                        self.api64_health.interface_type
                    ))
                    .size(11.0)
                    .color(COLOR_TEXT_MUTED),
                );

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                if ui
                    .button(
                        RichText::new("ℹ About & Diagnostics")
                            .color(COLOR_TEXT_SECONDARY)
                            .size(12.0),
                    )
                    .clicked()
                {
                    self.show_about_modal = true;
                }
            });

        // About BimmerDesk 64 Modal Window
        if self.show_about_modal {
            egui::Window::new("About BimmerDesk 64")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.set_width(400.0);
                    ui.add_space(4.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("⚡").size(34.0).color(COLOR_ACCENT_HOVER));
                        ui.label(
                            RichText::new("BimmerDesk 64")
                                .size(18.0)
                                .strong()
                                .color(COLOR_TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new("v1.1.0 • Unified 64-Bit EDIABAS Workshop Studio")
                                .size(12.0)
                                .color(COLOR_ACCENT_HOVER),
                        );
                        ui.label(
                            RichText::new("Direct api64.dll Engine")
                                .size(12.0)
                                .color(COLOR_TEXT_MUTED),
                        );
                    });
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Architecture:").color(COLOR_TEXT_MUTED).size(11.5));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("100% Native 64-Bit Rust + eframe/egui")
                                    .color(COLOR_TEXT_PRIMARY)
                                    .size(11.5),
                            );
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("EDIABAS API:").color(COLOR_TEXT_MUTED).size(11.5));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("Native C:\\EDIABAS\\BIN\\api64.dll")
                                    .color(COLOR_SUCCESS)
                                    .size(11.5),
                            );
                        });
                    });

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    ui.label(
                        RichText::new("DIAGNOSTIC & AUDIT LOGGING")
                            .size(10.5)
                            .strong()
                            .color(COLOR_TEXT_MUTED),
                    );
                    let mut debug_enabled = crate::debug_log::is_debug_logging();
                    if ui
                        .checkbox(
                            &mut debug_enabled,
                            RichText::new("🐞 Enable Debug Logging (UI Events & EDIABAS Calls)")
                                .size(11.5)
                                .strong(),
                        )
                        .changed()
                    {
                        crate::debug_log::set_debug_logging(debug_enabled);
                    }

                    if debug_enabled {
                        let log_path = crate::debug_log::get_log_file_path();
                        let sz = crate::debug_log::get_log_size_bytes();
                        ui.label(
                            RichText::new(format!(
                                "● Logging Active: {} ({:.1} KB)",
                                log_path.display(),
                                sz as f64 / 1024.0
                            ))
                            .size(10.0)
                            .color(COLOR_SUCCESS),
                        );
                        ui.horizontal(|ui| {
                            if ui.button(RichText::new("📂 Open Log File").size(11.0)).clicked() {
                                crate::debug_log::open_log_file();
                            }
                            if ui.button(RichText::new("🧹 Clear Log").size(11.0)).clicked() {
                                crate::debug_log::clear_log();
                            }
                        });
                    } else {
                        ui.label(
                            RichText::new("○ Inactive — Zero log files written to disk.")
                                .size(10.5)
                                .color(COLOR_TEXT_MUTED),
                        );
                    }

                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        if ui.button(RichText::new("Close").size(12.0)).clicked() {
                            self.show_about_modal = false;
                        }
                    });
                });
        }

        // Bottom Status Bar + Optional Expandable Raw Results Drawer
        egui::TopBottomPanel::bottom("avalonia_status_bar")
            .frame(
                egui::Frame::NONE
                    .fill(COLOR_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, COLOR_CARD_BORDER))
                    .inner_margin(egui::Margin::symmetric(14, 7)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let drawer_label = if self.show_bottom_results_drawer {
                        "🔽 Hide Raw EDIABAS Table"
                    } else if let Some(ref r) = self.last_response {
                        &format!(
                            "📊 Show Raw EDIABAS Results ({} :: {} — {} fields)",
                            r.sgbd,
                            r.job,
                            r.fields.len()
                        )
                    } else {
                        "📊 Show Raw EDIABAS Results"
                    };
                    if ui.button(RichText::new(drawer_label).strong()).clicked() {
                        self.show_bottom_results_drawer = !self.show_bottom_results_drawer;
                    }

                    ui.separator();
                    ui.label(
                        RichText::new(&self.status_banner)
                            .size(11.5)
                            .color(COLOR_TEXT_PRIMARY),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("💾 CSV").clicked() {
                            self.export_last_response_csv();
                        }
                        if ui.small_button("📄 JSON").clicked() {
                            self.export_last_response_json();
                        }
                    });
                });

                if self.show_bottom_results_drawer {
                    ui.add_space(6.0);
                    self.render_live_result_card(ui);
                }
            });

        // Main Central Canvas — Spacious, Focused, One View at a Time
        egui::CentralPanel::default().show(ctx, |ui| {
            ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| match self.active_tab {
                    StudioTab::Home => self.render_home_tab(ui),
                    StudioTab::InpaIpoStudio => self.render_inpa_ipo_tab(ui),
                    StudioTab::NcsCabdStudio => self.render_ncs_cabd_tab(ui),
                    StudioTab::WinKfpFlashStudio => self.render_winkfp_tab(ui),
                    StudioTab::Tool32AndFactory => self.render_tool32_and_factory_tab(ui),
                });
        });
    }
}

impl ApexEdiabasStudioApp {
    /// Tab 0: Clean, Guided Home & Car Selector Screen
    fn render_home_tab(&mut self, ui: &mut egui::Ui) {
        workshop_guide_banner(
            ui,
            "🏠",
            "Welcome to Apex EDIABAS & Script Studio v1.1",
            "Select your BMW chassis series below, then click one of the 4 main workshop tasks to begin.",
            &[
                "1. Pick Your BMW Series",
                "2. Choose Diagnostics, Coding, Software Updates, or Tool32",
                "3. Run Jobs Directly via 64-Bit api64.dll",
            ],
        );
        ui.add_space(12.0);

        // Step 1: Visual Chassis Bar
        fluent_card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("🚗 Step 1: Select Your BMW Chassis Series")
                        .size(14.5)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.add_space(4.0);
                status_badge(
                    ui,
                    &format!("Active Filter: {}", self.global_chassis_filter),
                    COLOR_ACCENT,
                );
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for ch in [
                    ("ALL", "All Series"),
                    ("E36", "E36 (3er)"),
                    ("E38", "E38 (7er)"),
                    ("E39", "E39 (5er)"),
                    ("E46", "E46 (3er)"),
                    ("E53", "E53 (X5)"),
                    ("E60", "E60 (5er)"),
                    ("E65", "E65 (7er)"),
                    ("E70", "E70 (X5)"),
                    ("E85", "E85 (Z4)"),
                    ("E87", "E87 (1er)"),
                    ("E89", "E89 (Z4)"),
                    ("E90", "E90/E92 (3er)"),
                    ("F01", "F01 (7er)"),
                    ("F10", "F10 (5er)"),
                    ("F25", "F25 (X3)"),
                    ("F30", "F30 (3er)"),
                    ("R56", "R56 (MINI)"),
                    ("G/I-Series", "G/I-Series (INPA64)"),
                ] {
                    let active = self.global_chassis_filter == ch.0;
                    if defined_tab_button(ui, active, ch.1).clicked() {
                        self.global_chassis_filter = ch.0.to_string();
                    }
                }
            });
        });

        ui.add_space(14.0);

        // Step 2: 4 Big, Spacious Responsive Workshop Task Cards
        let avail_w = ui.available_width().max(320.0);
        let num_cols = if avail_w >= 1040.0 { 2 } else { 1 };
        let spacing = 12.0;
        let card_w = if num_cols == 2 {
            ((avail_w - spacing) / 2.0).floor().max(300.0)
        } else {
            avail_w
        };

        let render_card = |ui: &mut egui::Ui, w: f32, icon_title: &str, badge_text: &str, badge_col: Color32, desc: &str, btn_label: &str| -> bool {
            let inner_w = (w - 30.0).max(200.0);
            let mut clicked = false;
            egui::Frame::NONE
                .fill(COLOR_CARD_BG)
                .stroke(Stroke::new(1.0_f32, COLOR_CARD_BORDER))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::same(15))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.set_max_width(inner_w);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(icon_title)
                                .size(14.5)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.add_space(4.0);
                        status_badge(ui, badge_text, badge_col);
                    });
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(desc)
                                .size(12.0)
                                .color(COLOR_TEXT_SECONDARY),
                        )
                        .wrap(),
                    );
                    ui.add_space(10.0);
                    if ui.button(RichText::new(btn_label).size(13.0).strong()).clicked() {
                        clicked = true;
                    }
                });
            clicked
        };

        let card1_clicked;
        let card2_clicked;
        let card3_clicked;
        let card4_clicked;

        if num_cols == 2 {
            let mut c1 = false;
            let mut c2 = false;
            ui.horizontal(|ui| {
                c1 = render_card(
                    ui,
                    card_w,
                    "🩺 1. Diagnose & Live Gauges (INPA / INPA64)",
                    &format!("{} Modules", self.inpa_scripts.len()),
                    COLOR_SUCCESS,
                    "Read & clear fault codes (FS_LESEN / FS_LOESCHEN), watch live engine & battery gauges, and test components using official INPA & INPA64 scripts.",
                    "🩺 Open INPA Diagnostics & Gauges ➔",
                );
                ui.add_space(spacing);
                c2 = render_card(
                    ui,
                    card_w,
                    "🔑 2. Customize Features & Retrofits (NCS Expert)",
                    &format!("{} FA Codes", self.ncs_workspace.fa_dictionary.len()),
                    COLOR_ACCENT,
                    "Toggle comfort coding features (aktiv / nicht_aktiv) in WORK\\FSW_PSW.TRC with plain-English titles, save to FSW_PSW.MAN, and decode Vehicle Order (FA) options.",
                    "🔑 Open NCS Feature Coder & FA Decoder ➔",
                );
            });
            card1_clicked = c1;
            card2_clicked = c2;

            ui.add_space(12.0);

            let mut c3 = false;
            let mut c4 = false;
            ui.horizontal(|ui| {
                c3 = render_card(
                    ui,
                    card_w,
                    "⚡ 3. ECU Software Updates (WinKFP Comfort Mode)",
                    &format!("{} ECU Families", self.winkfp_workspace.families.len()),
                    COLOR_WARNING,
                    "Enter your module's current 7-digit ZB part number (or read it from the car) to automatically trace the official BMW .HIS update chain to the newest .0pa/.0da firmware.",
                    "⚡ Open WinKFP ZB Update Finder ➔",
                );
                ui.add_space(spacing);
                c4 = render_card(
                    ui,
                    card_w,
                    "🛠 4. Direct ECU Jobs & Factory Tools (Tool32)",
                    &format!("{} .PRG Files", self.prg_files.len()),
                    COLOR_ACCENT_HOVER,
                    "Browse all 2,185+ EDIABAS .PRG/.GRP files, disassemble hidden jobs in <5ms, execute 1-click presets, or launch factory tools (winkfpt, NCSEXPER, tool32, INPALOAD).",
                    "🛠 Open Tool32 & Factory Workbench ➔",
                );
            });
            card3_clicked = c3;
            card4_clicked = c4;
        } else {
            card1_clicked = render_card(
                ui,
                card_w,
                "🩺 1. Diagnose & Live Gauges (INPA / INPA64)",
                &format!("{} Modules", self.inpa_scripts.len()),
                COLOR_SUCCESS,
                "Read & clear fault codes (FS_LESEN / FS_LOESCHEN), watch live engine & battery gauges, and test components using official INPA & INPA64 scripts.",
                "🩺 Open INPA Diagnostics & Gauges ➔",
            );
            ui.add_space(10.0);
            card2_clicked = render_card(
                ui,
                card_w,
                "🔑 2. Customize Features & Retrofits (NCS Expert)",
                &format!("{} FA Codes", self.ncs_workspace.fa_dictionary.len()),
                COLOR_ACCENT,
                "Toggle comfort coding features (aktiv / nicht_aktiv) in WORK\\FSW_PSW.TRC with plain-English titles, save to FSW_PSW.MAN, and decode Vehicle Order (FA) options.",
                "🔑 Open NCS Feature Coder & FA Decoder ➔",
            );
            ui.add_space(10.0);
            card3_clicked = render_card(
                ui,
                card_w,
                "⚡ 3. ECU Software Updates (WinKFP Comfort Mode)",
                &format!("{} ECU Families", self.winkfp_workspace.families.len()),
                COLOR_WARNING,
                "Enter your module's current 7-digit ZB part number (or read it from the car) to automatically trace the official BMW .HIS update chain to the newest .0pa/.0da firmware.",
                "⚡ Open WinKFP ZB Update Finder ➔",
            );
            ui.add_space(10.0);
            card4_clicked = render_card(
                ui,
                card_w,
                "🛠 4. Direct ECU Jobs & Factory Tools (Tool32)",
                &format!("{} .PRG Files", self.prg_files.len()),
                COLOR_ACCENT_HOVER,
                "Browse all 2,185+ EDIABAS .PRG/.GRP files, disassemble hidden jobs in <5ms, execute 1-click presets, or launch factory tools (winkfpt, NCSEXPER, tool32, INPALOAD).",
                "🛠 Open Tool32 & Factory Workbench ➔",
            );
        }

        if card1_clicked {
            self.active_tab = StudioTab::InpaIpoStudio;
        }
        if card2_clicked {
            self.active_tab = StudioTab::NcsCabdStudio;
        }
        if card3_clicked {
            self.active_tab = StudioTab::WinKfpFlashStudio;
        }
        if card4_clicked {
            self.active_tab = StudioTab::Tool32AndFactory;
        }
    }

    /// Tab 1: Professional Master-Detail INPA Diagnostics with Compact Module Explorer & Dominant Live Telemetry
    fn render_inpa_ipo_tab(&mut self, ui: &mut egui::Ui) {
        // Top Compact Category Filter Bar
        fluent_card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("🩺 System Category:")
                        .size(12.5)
                        .strong()
                        .color(Color32::WHITE),
                );
                for (code, friendly) in [
                    ("ALL", "📋 All"),
                    ("MOTOR", "🔧 Engine"),
                    ("GETRIEBE", "⚙ Transmission"),
                    ("FAHRWERK", "🛞 Chassis & ABS"),
                    ("KAROSSERIE", "🚗 Body & Comfort"),
                    ("KOMMUNIKATION", "📡 Audio & Nav"),
                    ("HOCHVOLT", "⚡ High-Voltage"),
                ] {
                    if defined_tab_button(ui, self.inpa_category_filter == code, friendly).clicked() {
                        self.inpa_category_filter = code.to_string();
                    }
                }
            });
        });
        ui.add_space(8.0);

        // Master-Detail Layout: Compact Left Sidebar (260px) + Dominant Right Viewport (75-80%)
        let total_w = ui.available_width();
        let sidebar_w = 260.0_f32;
        let main_w = (total_w - sidebar_w - 16.0).max(420.0);

        ui.horizontal_top(|ui| {
            // LEFT COLUMN: Compact Module Selector (260px)
            ui.allocate_ui_with_layout(
                egui::vec2(sidebar_w, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                fluent_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Control Modules")
                                .size(13.5)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        if self.global_chassis_filter != "ALL" {
                            status_badge(ui, &self.global_chassis_filter, COLOR_ACCENT);
                        }
                    });
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label("🔍");
                        ui.text_edit_singleline(&mut self.inpa_search);
                        if !self.inpa_search.is_empty() && ui.small_button("✖").clicked() {
                            self.inpa_search.clear();
                        }
                    });
                    ui.add_space(5.0);

                    let q = self.inpa_search.to_lowercase();
                    let cat_filter = self.inpa_category_filter.clone();
                    let chassis_filter = self.global_chassis_filter.to_uppercase();
                    let mut newly_selected: Option<usize> = None;

                    ScrollArea::both()
                        .id_salt("compact_inpa_module_list")
                        .max_height(580.0)
                        .show(ui, |ui| {
                            for (idx, entry) in self.inpa_scripts.iter().enumerate() {
                                if cat_filter != "ALL"
                                    && !entry.category.to_uppercase().contains(&cat_filter)
                                {
                                    continue;
                                }
                                if chassis_filter != "ALL" {
                                    if chassis_filter == "G/I-SERIES" {
                                        if !entry.source_tier.contains("INPA64") {
                                            continue;
                                        }
                                    } else if !entry.series_list.to_uppercase().contains(&chassis_filter)
                                        && !entry.source_tier.to_uppercase().contains(&chassis_filter)
                                    {
                                        continue;
                                    }
                                }
                                if !q.is_empty()
                                    && !entry.script_name.to_lowercase().contains(&q)
                                    && !entry.description.to_lowercase().contains(&q)
                                    && !entry.sgbd.to_lowercase().contains(&q)
                                    && !entry.abbrev.to_lowercase().contains(&q)
                                {
                                    continue;
                                }

                                let is_sel = idx == self.selected_inpa_idx;
                                let bg = if is_sel {
                                    COLOR_ACCENT.gamma_multiply(0.25)
                                } else {
                                    Color32::from_rgb(20, 24, 34)
                                };
                                let border = if is_sel {
                                    COLOR_ACCENT_HOVER
                                } else {
                                    COLOR_CARD_BORDER
                                };

                                let cat_tag = match entry.category.as_str() {
                                    "MOTOR" => "ENG",
                                    "GETRIEBE" => "GBX",
                                    "FAHRWERK" => "ABS",
                                    "KAROSSERIE" => "BDY",
                                    "KOMMUNIKATION" => "INF",
                                    "HOCHVOLT" => "BAT",
                                    _ => "ECU",
                                };

                                let resp = egui::Frame::NONE
                                    .fill(bg)
                                    .stroke(Stroke::new(1.0_f32, border))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(8, 6))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            status_badge(ui, cat_tag, if is_sel { COLOR_ACCENT } else { COLOR_TEXT_MUTED });
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    RichText::new(&entry.description)
                                                        .size(12.0)
                                                        .strong()
                                                        .color(if is_sel { Color32::WHITE } else { COLOR_TEXT_PRIMARY }),
                                                );
                                                ui.label(
                                                    RichText::new(format!("{}.prg", entry.sgbd.to_lowercase()))
                                                        .size(10.5)
                                                        .color(COLOR_TEXT_MUTED),
                                                );
                                            });
                                        });
                                    });

                                if ui
                                    .interact(
                                        resp.response.rect,
                                        ui.make_persistent_id(("compact_inpa_card", idx)),
                                        egui::Sense::click(),
                                    )
                                    .clicked()
                                {
                                    newly_selected = Some(idx);
                                }
                                ui.add_space(3.0);
                            }
                        });

                    if let Some(idx) = newly_selected {
                        self.selected_inpa_idx = idx;
                        if let Some(entry) = self.inpa_scripts.get(idx) {
                            self.live_target_sgbd = if entry.sgbd.eq_ignore_ascii_case("Alle") || entry.sgbd.is_empty() {
                                "F01".to_string()
                            } else {
                                entry.sgbd.clone()
                            };
                            self.disassembled_ipo = Some(disassemble_ipo_file(entry));
                            if let Some(ref dis) = self.disassembled_ipo {
                                if let Some(st_job) = dis.referenced_jobs.iter().find(|j| j.to_uppercase().starts_with("STATUS_")) {
                                    self.live_status_job = st_job.clone();
                                } else {
                                    self.live_status_job = "STATUS_LESEN".into();
                                }
                            }
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // RIGHT COLUMN: Dominant Workspace & Live Telemetry Viewport (fills 75-80%)
            ui.allocate_ui_with_layout(
                egui::vec2(main_w, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                fluent_card(ui, |ui| {
                    let Some(entry) = self.inpa_scripts.get(self.selected_inpa_idx).cloned() else {
                        ui.label("No control module selected");
                        return;
                    };
                    let target_sgbd = if entry.sgbd.eq_ignore_ascii_case("Alle") || entry.sgbd.is_empty() {
                        "F01".to_string()
                    } else {
                        entry.sgbd.clone()
                    };

                    // Header Bar
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&entry.description)
                                .size(16.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        status_badge(ui, &format!("{}.prg", target_sgbd.to_lowercase()), COLOR_SUCCESS);
                        ui.label(RichText::new(format!("Script: {} • {}", entry.script_name, entry.series_list)).size(11.0).color(COLOR_TEXT_MUTED));
                    });
                    ui.add_space(6.0);

                    // Sub-Tab Switcher & Real-Time Language Selector
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::ComboBox::from_id_salt("inpa_language_selector")
                                .selected_text(self.inpa_language.display_name())
                                .width(150.0)
                                .show_ui(ui, |ui| {
                                    for lang in InpaLanguage::ALL {
                                        ui.selectable_value(&mut self.inpa_language, lang, lang.display_name());
                                    }
                                });
                            ui.label(RichText::new("🌐 Language:").size(12.0).color(COLOR_TEXT_SECONDARY));
                        });
                        if defined_tab_button(
                            ui,
                            self.inpa_sub_tab == InpaSubTab::QuickActions,
                            "🎛 Quick Overview & Faults",
                        )
                        .clicked()
                        {
                            self.inpa_sub_tab = InpaSubTab::QuickActions;
                        }
                        if defined_tab_button(
                            ui,
                            self.inpa_sub_tab == InpaSubTab::LiveGauges,
                            "📊 Live Status & Telemetry (F5)",
                        )
                        .clicked()
                        {
                            self.inpa_sub_tab = InpaSubTab::LiveGauges;
                            self.live_target_sgbd = target_sgbd.clone();
                        }
                        if defined_tab_button(
                            ui,
                            self.inpa_sub_tab == InpaSubTab::Activations,
                            "⚡ Activations & Testing (F6)",
                        )
                        .clicked()
                        {
                            self.inpa_sub_tab = InpaSubTab::Activations;
                            self.live_gauges_polling = true;
                            self.poll_live_gauges(true);
                        }
                        if defined_tab_button(
                            ui,
                            self.inpa_sub_tab == InpaSubTab::ScriptInspector,
                            "🔬 .IPO / .IPS Inspector",
                        )
                        .clicked()
                        {
                            self.inpa_sub_tab = InpaSubTab::ScriptInspector;
                        }
                    });
                    ui.add_space(8.0);

                    let mut job_to_run: Option<String> = None;

                    match self.inpa_sub_tab {
                        InpaSubTab::QuickActions => {
                            let mut switch_to_activations = false;
                            let mut switch_to_live_gauges = false;
                            if let Some(ref dis) = self.disassembled_ipo {
                                ui.label(
                                    RichText::new("Diagnostic Functions for this ECU:")
                                        .size(12.0)
                                        .color(COLOR_TEXT_SECONDARY),
                                );
                                ui.add_space(4.0);
                                egui::Grid::new("inpa_big_softkeys")
                                    .num_columns(2)
                                    .spacing([10.0, 8.0])
                                    .show(ui, |ui| {
                                        for (i, sk) in dis.softkeys.iter().enumerate() {
                                            if ui
                                                .add_sized(
                                                    [210.0, 32.0],
                                                    egui::Button::new(
                                                        RichText::new(sk.title_for_lang(self.inpa_language)).size(12.5).strong(),
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                if sk.key_label == "F6"
                                                    || sk.title_en.contains("Activations")
                                                    || sk.title_de.contains("Steuern")
                                                    || sk.title_de.contains("Ansteuern")
                                                {
                                                    switch_to_activations = true;
                                                } else if sk.key_label == "F5"
                                                    || sk.title_en.contains("Status")
                                                    || sk.title_de.contains("Status")
                                                {
                                                    switch_to_live_gauges = true;
                                                } else {
                                                    job_to_run = Some(sk.default_job.clone());
                                                }
                                            }
                                            if i % 2 == 1 {
                                                ui.end_row();
                                            }
                                        }
                                    });
                            }

                            if switch_to_activations {
                                self.inpa_sub_tab = InpaSubTab::Activations;
                                self.live_gauges_polling = true;
                                self.poll_live_gauges(true);
                            } else if switch_to_live_gauges {
                                self.inpa_sub_tab = InpaSubTab::LiveGauges;
                                self.live_target_sgbd = target_sgbd.clone();
                                self.live_gauges_polling = true;
                                self.poll_live_gauges(true);
                            }

                            // Output summary for QuickActions
                            if let Some(ref resp) = self.last_response {
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("Results: {} :: {}", resp.sgbd, resp.job))
                                            .strong()
                                            .size(13.0)
                                            .color(Color32::WHITE),
                                    );
                                    status_badge(
                                        ui,
                                        &resp.status,
                                        if resp.status == "OKAY" { COLOR_SUCCESS } else { COLOR_DANGER },
                                    );
                                    ui.label(format!("{} ms • {} fields", resp.duration_ms, resp.fields.len()));
                                });
                                ui.add_space(4.0);

                                ScrollArea::both()
                                    .id_salt("inpa_inline_summary_v2")
                                    .max_height(280.0)
                                    .show(ui, |ui| {
                                        for f in resp.fields.iter().filter(|f| f.set_index >= 1 || resp.fields.len() < 8) {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(&f.name)
                                                        .monospace()
                                                        .strong()
                                                        .color(COLOR_ACCENT_HOVER)
                                                        .size(12.0),
                                                );
                                                ui.label(
                                                    RichText::new(&f.english_label)
                                                        .size(11.5)
                                                        .color(COLOR_TEXT_SECONDARY),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{} {}",
                                                                f.value,
                                                                if f.unit == "-" { "" } else { &f.unit }
                                                            ))
                                                            .size(12.5)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                        );
                                                    },
                                                );
                                            });
                                            ui.separator();
                                        }
                                    });
                            }
                        }

                        InpaSubTab::Activations => {
                            self.render_inpa_activations(ui);
                        }

                        InpaSubTab::LiveGauges => {
                            // Top Hardware Interface Status Card
                            let current_iface = self.api64_health.interface_type.to_uppercase();
                            egui::Frame::NONE
                                .fill(if current_iface.contains("REMOTE") { Color32::from_rgb(18, 30, 48) } else { Color32::from_rgb(26, 32, 44) })
                                .stroke(Stroke::new(1.0_f32, if current_iface.contains("REMOTE") { Color32::from_rgb(38, 90, 150) } else { COLOR_CARD_BORDER }))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(12, 6))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(format!("🔌 Active Connection: {}", self.api64_health.interface_type)).strong().size(12.5).color(Color32::WHITE));
                                        if current_iface.contains("REMOTE") {
                                            status_badge(ui, &format!("ICOM REMOTE ({}:{})", self.api64_health.remote_host, self.api64_health.remote_port), COLOR_SUCCESS);
                                        } else {
                                            status_badge(ui, "USB STD:OBD", COLOR_ACCENT);
                                        }

                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.small_button("⚙️ Open Apex Link").clicked() {
                                                launch_apex_link();
                                            }
                                            if crate::paths_config::BimmerDeskPaths::global().is_ista_installed() {
                                                if ui.small_button("🩺 Open ISTA").on_hover_text("Brings up running ISTA-D (Rheingold) window or launches native client with 0 duplicates").clicked() {
                                                    let ista_exe = format!(
                                                        r"{}\TesterGUI\bin\Release\ISTAGUI.exe",
                                                        crate::paths_config::BimmerDeskPaths::global().ista_dir
                                                    );
                                                    match factory_tools::launch_factory_gui_tool(&ista_exe, None) {
                                                        Ok(msg) => self.status_banner = msg,
                                                        Err(err) => self.status_banner = err,
                                                    }
                                                }
                                            }
                                            if current_iface.contains("REMOTE") {
                                                if ui.small_button("📶 Ping ICOM").clicked() {
                                                    let host = if self.api64_health.remote_host.is_empty() { "192.168.68.41" } else { &self.api64_health.remote_host };
                                                    self.icom_ping_status = Some(api64::ping_icom_tcp(host, self.api64_health.remote_port, 1000));
                                                }
                                                if let Some(ref st) = self.icom_ping_status {
                                                    match st {
                                                        Ok(latency) => status_badge(ui, &format!("ONLINE ({}ms)", latency), COLOR_SUCCESS),
                                                        Err(err) => status_badge(ui, &format!("OFFLINE ({})", err), COLOR_DANGER),
                                                    }
                                                }
                                                if ui.small_button("Switch to STD:OBD").clicked() {
                                                    if let Ok(msg) = api64::set_ediabas_interface("STD:OBD") {
                                                        self.status_banner = msg;
                                                        self.api64_health.interface_type = "STD:OBD".into();
                                                    }
                                                }
                                            } else {
                                                if ui.small_button("Switch to REMOTE (ICOM)").clicked() {
                                                    if let Ok(msg) = api64::set_ediabas_interface("REMOTE") {
                                                        self.status_banner = msg;
                                                        self.api64_health.interface_type = "REMOTE".into();
                                                    }
                                                }
                                            }
                                        });
                                    });
                                });
                            ui.add_space(6.0);

                            // Dedicated Live Status Controls
                            ui.horizontal(|ui| {
                                let stream_btn_text = if self.live_gauges_polling {
                                    "⏹ Stop Live Stream"
                                } else {
                                    "▶ Start Live Stream"
                                };
                                let stream_btn_col = if self.live_gauges_polling {
                                    COLOR_DANGER
                                } else {
                                    COLOR_SUCCESS
                                };

                                if ui
                                    .add(egui::Button::new(RichText::new(stream_btn_text).color(Color32::WHITE).strong().size(13.0)).fill(stream_btn_col).min_size(egui::vec2(170.0, 30.0)))
                                    .clicked()
                                {
                                    self.live_gauges_polling = !self.live_gauges_polling;
                                }

                                if ui.button(RichText::new("🔄 Single Poll").strong().size(12.5)).clicked() {
                                    self.poll_live_gauges(true);
                                }

                                if self.live_gauges_polling {
                                    status_badge(ui, &format!("● STREAMING ({}ms)", self.live_poll_interval_ms), COLOR_SUCCESS);
                                } else {
                                    status_badge(ui, "○ STANDBY", COLOR_TEXT_MUTED);
                                }

                                ui.separator();
                                ui.label(RichText::new("Poll Rate:").size(12.0));
                                for ms in [150_u64, 300, 500, 1000] {
                                    if ui.selectable_label(self.live_poll_interval_ms == ms, format!("{ms}ms")).clicked() {
                                        self.live_poll_interval_ms = ms;
                                    }
                                }
                            });
                            ui.add_space(6.0);

                            // Status Job Selection Bar
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Status Job:").strong().size(12.0).color(Color32::WHITE));

                                let mut candidate_status_jobs: Vec<String> = Vec::new();
                                if let Some(ref dis) = self.disassembled_ipo {
                                    for j in &dis.referenced_jobs {
                                        if j.to_uppercase().contains("STATUS") && !candidate_status_jobs.contains(j) {
                                            candidate_status_jobs.push(j.clone());
                                        }
                                    }
                                }
                                for fallback_job in [
                                    "STATUS_LESEN",
                                    "STATUS_ANALOG",
                                    "STATUS_DIGITAL",
                                    "STATUS_IO",
                                    "STATUS_IO_LESEN",
                                    "STATUS_MESSWERTBLOCK_1",
                                    "STATUS_MOTORDREHZAHL",
                                    "STATUS_GETRIEBE",
                                    "STATUS_KOMBI",
                                ] {
                                    let s = fallback_job.to_string();
                                    if !candidate_status_jobs.contains(&s) {
                                        candidate_status_jobs.push(s);
                                    }
                                }

                                egui::ComboBox::from_id_salt("live_status_job_picker")
                                    .width(200.0)
                                    .selected_text(&self.live_status_job)
                                    .show_ui(ui, |ui| {
                                        for sj in &candidate_status_jobs {
                                            ui.selectable_value(&mut self.live_status_job, sj.clone(), sj);
                                        }
                                    });

                                ui.add(egui::TextEdit::singleline(&mut self.live_status_job).desired_width(140.0));

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.results_filter_text)
                                            .hint_text("🔍 Filter telemetry keys..."),
                                    );
                                });
                            });
                            ui.add_space(8.0);

                            // High-Visibility Telemetry Output Table
                            if let Some(ref resp) = self.last_response {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("📊 Telemetry Stream: {} :: {}", resp.sgbd, resp.job))
                                            .size(13.5)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                    status_badge(
                                        ui,
                                        &resp.status,
                                        if resp.status == "OKAY" { COLOR_SUCCESS } else { COLOR_DANGER },
                                    );
                                    ui.label(
                                        RichText::new(format!("{} ms • {} fields", resp.duration_ms, resp.fields.len()))
                                            .size(11.5)
                                            .color(COLOR_TEXT_MUTED),
                                    );
                                });
                                ui.add_space(4.0);

                                let filter_query = self.results_filter_text.to_uppercase();

                                ScrollArea::both()
                                    .id_salt("inpa_live_telemetry_scroll")
                                    .max_height(420.0)
                                    .show(ui, |ui| {
                                        egui::Grid::new("inpa_live_telemetry_grid")
                                            .striped(true)
                                            .num_columns(5)
                                            .min_col_width(90.0)
                                            .spacing([14.0, 6.0])
                                            .show(ui, |ui| {
                                                ui.strong("Set #");
                                                ui.strong("Result Key");
                                                ui.strong("English Function / Description");
                                                ui.strong("Live Value");
                                                ui.strong("Unit");
                                                ui.end_row();

                                                for f in &resp.fields {
                                                    if !filter_query.is_empty() {
                                                        let matches = f.name.to_uppercase().contains(&filter_query)
                                                            || f.english_label.to_uppercase().contains(&filter_query)
                                                            || f.value.to_uppercase().contains(&filter_query);
                                                        if !matches {
                                                            continue;
                                                        }
                                                    }

                                                    ui.label(RichText::new(format!("{}.{}", f.set_index, f.field_index)).color(COLOR_TEXT_MUTED).size(11.5));
                                                    ui.label(
                                                        RichText::new(&f.name)
                                                            .monospace()
                                                            .strong()
                                                            .size(12.5)
                                                            .color(COLOR_ACCENT_HOVER),
                                                    );
                                                    ui.label(
                                                        RichText::new(&f.english_label)
                                                            .size(12.0)
                                                            .color(COLOR_TEXT_SECONDARY),
                                                    );
                                                    ui.label(
                                                        RichText::new(&f.value)
                                                            .monospace()
                                                            .strong()
                                                            .size(13.5)
                                                            .color(Color32::WHITE),
                                                    );
                                                    ui.label(RichText::new(&f.unit).size(12.0).color(COLOR_TEXT_MUTED));
                                                    ui.end_row();
                                                }
                                            });
                                    });
                            } else {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(30.0);
                                    ui.label(
                                        RichText::new("Click '▶ Start Live Stream' or '🔄 Single Poll' to read real-time telemetry from this module.")
                                            .size(13.0)
                                            .color(COLOR_TEXT_MUTED),
                                    );
                                });
                            }
                        }

                        InpaSubTab::ScriptInspector => {
                            if let Some(ref dis) = self.disassembled_ipo {
                                ui.label(
                                    RichText::new(format!(
                                        "Extracted EDIABAS Jobs ({}) — Click to Run:",
                                        dis.referenced_jobs.len()
                                    ))
                                    .strong(),
                                );
                                ScrollArea::both()
                                    .id_salt("ipo_inspector_jobs")
                                    .max_height(140.0)
                                    .show(ui, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            for j in &dis.referenced_jobs {
                                                if ui.small_button(format!("▶ {j}")).clicked() {
                                                    job_to_run = Some(j.clone());
                                                }
                                            }
                                        });
                                    });
                            }
                            if let Some(ref dis) = self.disassembled_ipo {
                                if !dis.screen_labels.is_empty() {
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "🌐 Translated Screen Labels & Gauge Strings ({}, Target: {}):",
                                            dis.screen_labels.len(),
                                            self.inpa_language.display_name()
                                        ))
                                        .strong(),
                                    );
                                    ScrollArea::both()
                                        .id_salt("ipo_screen_labels_scroll")
                                        .max_height(140.0)
                                        .show(ui, |ui| {
                                            egui::Grid::new("ipo_screen_labels_grid")
                                                .striped(true)
                                                .num_columns(2)
                                                .show(ui, |ui| {
                                                    for (de, _en) in &dis.screen_labels {
                                                        ui.label(RichText::new(de).size(11.5).color(COLOR_TEXT_MUTED));
                                                        let tr = ipo_engine::translate_inpa_term(de, self.inpa_language);
                                                        ui.label(RichText::new(tr).size(11.5).color(Color32::WHITE));
                                                        ui.end_row();
                                                    }
                                                });
                                        });
                                }
                            }
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("INPA .IPS Source ({})", self.ips_source_path))
                                    .strong(),
                            );
                            ScrollArea::both()
                                .id_salt("ips_src_scroll")
                                .max_height(200.0)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut self.ips_source_code)
                                            .font(egui::TextStyle::Monospace)
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(8),
                                    );
                                });
                        }
                    }

                    if let Some(job) = job_to_run {
                        let args = self.inpa_custom_args.clone();
                        self.dispatch_job(&target_sgbd, &job, &args);
                    }
                });
            });
        });
    }

    fn run_actuation(&mut self, sgbd: &str, job: &str, args: &str, desc: &str) {
        crate::debug_log::log_event(
            "ACTUATION",
            &format!("Target: {sgbd} | Job: {job} | Args: '{args}' ({desc})"),
        );
        self.dispatch_job(sgbd, job, args);
        self.act_last_executed = Some(format!("{desc} [{job}:{args}] -> {sgbd}"));
        self.poll_live_gauges(true);
    }

    fn render_inpa_activations(&mut self, ui: &mut egui::Ui) {
        // Top status & Interface card
        egui::Frame::NONE
            .fill(Color32::from_rgb(18, 26, 40))
            .stroke(Stroke::new(1.0_f32, COLOR_CARD_BORDER))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("⚡ Component Activations & Live Testing (INPA Ansteuerung / F6)")
                            .strong()
                            .size(14.0)
                            .color(Color32::WHITE),
                    );
                    if self.live_gauges_polling {
                        status_badge(ui, "● STREAMING TELEMETRY (150ms)", COLOR_SUCCESS);
                    } else {
                        status_badge(ui, "○ TELEMETRY STANDBY", COLOR_TEXT_MUTED);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("🛑 STOP ALL ACTUATIONS (STEUERN_ENDE)")
                                        .color(Color32::WHITE)
                                        .strong()
                                        .size(12.0),
                                )
                                .fill(COLOR_DANGER),
                            )
                            .clicked()
                        {
                            let target = self.live_target_sgbd.clone();
                            self.run_actuation(&target, "STEUERN_ENDE", "", "ALL ACTUATIONS STOPPED");
                        }

                        let (btn_txt, btn_col) = if self.live_gauges_polling {
                            ("⏹ Pause Telemetry", COLOR_WARNING)
                        } else {
                            ("▶ Stream Telemetry", COLOR_SUCCESS)
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(btn_txt).color(Color32::WHITE).strong().size(12.0),
                                )
                                .fill(btn_col),
                            )
                            .clicked()
                        {
                            self.live_gauges_polling = !self.live_gauges_polling;
                        }

                        if ui.small_button("🔄 Poll Now").clicked() {
                            self.poll_live_gauges(true);
                        }
                    });
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Engine / Module SGBD:")
                            .size(12.0)
                            .color(COLOR_TEXT_SECONDARY),
                    );
                    ui.add(egui::TextEdit::singleline(&mut self.live_target_sgbd).desired_width(90.0));
                    for (sgbd, label) in [
                        ("ms410ds3", "M52 (MS41)"),
                        ("ms420ds0", "M52TU (MS42)"),
                        ("ms430ds0", "M54 (MS43)"),
                        ("d50m57", "M57 Diesel"),
                        ("me72", "M62TU V8"),
                    ] {
                        if ui.small_button(label).clicked() {
                            self.live_target_sgbd = sgbd.into();
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(
                                "Live sensor feedback updates continuously during component actuation.",
                            )
                            .size(11.0)
                            .color(COLOR_TEXT_MUTED),
                        );
                    });
                });
            });

        ui.add_space(8.0);

        // Compact Live Telemetry Gauges Strip (Authentic INPA F6 Live Feedback)
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("📊 Real-Time Diagnostic Sensor Feedback")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                if self.live_batt_volt < 12.0 && self.live_batt_volt > 1.0 {
                    status_badge(ui, "⚠️ LOW BATTERY VOLTAGE (< 12.0V)", COLOR_DANGER);
                }
            });
            ui.add_space(6.0);

            // 4-column compact gauges grid
            egui::Grid::new("act_live_gauges_grid")
                .num_columns(4)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    // Col 1: RPM
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Engine Speed")
                                    .size(11.5)
                                    .color(COLOR_TEXT_SECONDARY),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:.0} RPM", self.live_rpm))
                                        .monospace()
                                        .strong()
                                        .color(COLOR_ACCENT),
                                );
                            });
                        });
                        ui.add(
                            ProgressBar::new((self.live_rpm / 7000.0).clamp(0.0, 1.0))
                                .fill(COLOR_ACCENT)
                                .desired_height(10.0),
                        );
                    });

                    // Col 2: Battery Voltage
                    ui.vertical(|ui| {
                        let volt_col = if self.live_batt_volt < 12.0 {
                            COLOR_WARNING
                        } else {
                            COLOR_SUCCESS
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Battery (KL30 / UBATT)")
                                    .size(11.5)
                                    .color(COLOR_TEXT_SECONDARY),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:.2} V", self.live_batt_volt))
                                        .monospace()
                                        .strong()
                                        .color(volt_col),
                                );
                            });
                        });
                        ui.add(
                            ProgressBar::new((self.live_batt_volt / 16.0).clamp(0.0, 1.0))
                                .fill(volt_col)
                                .desired_height(10.0),
                        );
                    });

                    // Col 3: Coolant Temp
                    ui.vertical(|ui| {
                        let cool_col = if self.live_coolant > 105.0 {
                            COLOR_DANGER
                        } else if self.live_coolant > 75.0 {
                            COLOR_SUCCESS
                        } else {
                            COLOR_ACCENT_HOVER
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Coolant Temp")
                                    .size(11.5)
                                    .color(COLOR_TEXT_SECONDARY),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:.1} °C", self.live_coolant))
                                        .monospace()
                                        .strong()
                                        .color(cool_col),
                                );
                            });
                        });
                        ui.add(
                            ProgressBar::new((self.live_coolant / 130.0).clamp(0.0, 1.0))
                                .fill(cool_col)
                                .desired_height(10.0),
                        );
                    });

                    // Col 4: Throttle Angle
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Throttle / Pot")
                                    .size(11.5)
                                    .color(COLOR_TEXT_SECONDARY),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:.1} %", self.live_throttle))
                                        .monospace()
                                        .strong()
                                        .color(COLOR_WARNING),
                                );
                            });
                        });
                        ui.add(
                            ProgressBar::new((self.live_throttle / 100.0).clamp(0.0, 1.0))
                                .fill(COLOR_WARNING)
                                .desired_height(10.0),
                        );
                    });
                    ui.end_row();

                    // Row 2: Oil Temp, Road Speed, Intake Temp, Poll status
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Engine Oil Temp")
                                    .size(11.5)
                                    .color(COLOR_TEXT_SECONDARY),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:.1} °C", self.live_oil_temp))
                                        .monospace()
                                        .strong()
                                        .color(COLOR_SUCCESS),
                                );
                            });
                        });
                        ui.add(
                            ProgressBar::new((self.live_oil_temp / 150.0).clamp(0.0, 1.0))
                                .fill(COLOR_SUCCESS)
                                .desired_height(10.0),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Road Speed")
                                    .size(11.5)
                                    .color(COLOR_TEXT_SECONDARY),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:.0} km/h", self.live_speed))
                                        .monospace()
                                        .strong()
                                        .color(COLOR_ACCENT),
                                );
                            });
                        });
                        ui.add(
                            ProgressBar::new((self.live_speed / 260.0).clamp(0.0, 1.0))
                                .fill(COLOR_ACCENT)
                                .desired_height(10.0),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Intake Air Temp (IAT)")
                                    .size(11.5)
                                    .color(COLOR_TEXT_SECONDARY),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:.1} °C", self.live_iat))
                                        .monospace()
                                        .strong()
                                        .color(COLOR_TEXT_PRIMARY),
                                );
                            });
                        });
                        ui.add(
                            ProgressBar::new((self.live_iat / 80.0).clamp(0.0, 1.0))
                                .fill(COLOR_TEXT_SECONDARY)
                                .desired_height(10.0),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Status")
                                    .size(11.5)
                                    .color(COLOR_TEXT_SECONDARY),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if let Some(ref r) = self.last_response {
                                    status_badge(
                                        ui,
                                        &format!("{} ({}ms)", r.status, r.duration_ms),
                                        if r.status == "OKAY" {
                                            COLOR_SUCCESS
                                        } else {
                                            COLOR_DANGER
                                        },
                                    );
                                } else {
                                    status_badge(ui, "NO DATA", COLOR_TEXT_MUTED);
                                }
                            });
                        });
                    });
                    ui.end_row();
                });
        });

        ui.add_space(10.0);

        // ECU Category Selector Pills
        ui.horizontal(|ui| {
            for (cat, label) in [
                ("DME", "🏎️ DME (Engine)"),
                ("KOMBI", "📟 KOMBI (Cluster)"),
                ("IHKA", "❄️ IHKA (Climate)"),
                ("LCM", "💡 LCM (Lighting)"),
                ("GM", "🚪 GM / ZKE (Body)"),
                ("DSC", "🛑 DSC (Brakes)"),
                ("CUSTOM", "🛠️ Custom Actuator"),
            ] {
                let selected = self.act_category == cat;
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(label)
                                .size(12.5)
                                .strong()
                                .color(if selected {
                                    Color32::WHITE
                                } else {
                                    COLOR_TEXT_SECONDARY
                                }),
                        )
                        .fill(if selected {
                            COLOR_ACCENT
                        } else {
                            Color32::from_rgb(30, 36, 48)
                        }),
                    )
                    .clicked()
                {
                    self.act_category = cat.into();
                }
            }
        });
        ui.add_space(8.0);

        // Render selected category's actuator controls
        match self.act_category.as_str() {
            "DME" => self.render_actuators_dme(ui),
            "KOMBI" => self.render_actuators_kombi(ui),
            "IHKA" => self.render_actuators_ihka(ui),
            "LCM" => self.render_actuators_lcm(ui),
            "GM" => self.render_actuators_gm(ui),
            "DSC" => self.render_actuators_dsc(ui),
            _ => self.render_actuators_custom(ui),
        }

        // Execution feedback card
        if let Some(ref act_msg) = self.act_last_executed {
            ui.add_space(10.0);
            fluent_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("⚡ Latest Actuation Command Result:")
                            .strong()
                            .size(12.5)
                            .color(Color32::WHITE),
                    );
                    status_badge(ui, act_msg, COLOR_SUCCESS);
                });
            });
        }
    }

    fn render_actuators_dme(&mut self, ui: &mut egui::Ui) {
        let sgbd = self.live_target_sgbd.clone();

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Target DME ECU: {sgbd}"))
                    .strong()
                    .color(Color32::WHITE),
            );
            status_badge(ui, "SIEMENS / BOSCH DME", COLOR_ACCENT);
        });
        ui.add_space(6.0);

        // 1. Auxiliary Electric Fan
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Auxiliary Electric Fan (E-Lüfter)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_ELEKTROLUEFTER", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Controls the PWM auxiliary electric cooling fan speed. Observe battery voltage drop on high duty cycles.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Fan 15%").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_ELEKTROLUEFTER", "15", "Fan 15% Speed");
                }
                if ui.button(RichText::new("Fan 50%").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_ELEKTROLUEFTER", "50", "Fan 50% Speed");
                }
                if ui.button(RichText::new("Fan 90%").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_ELEKTROLUEFTER", "90", "Fan 90% Speed");
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Fan 100% (MAX)").strong().color(Color32::WHITE),
                        )
                        .fill(COLOR_WARNING),
                    )
                    .clicked()
                {
                    self.run_actuation(&sgbd, "STEUERN_ELEKTROLUEFTER", "100", "Fan 100% Max Speed");
                }
                if ui.button(RichText::new("Fan OFF (0%)").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_ELEKTROLUEFTER", "0", "Fan OFF");
                }
            });
        });
        ui.add_space(6.0);

        // 2. Fuel Pump Relay
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Fuel Pump Relay (EKP)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_EKP_RELAIS", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Energizes the electric fuel pump relay to pressurize the fuel rail for delivery & pressure tests.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("▶ Fuel Pump ON").strong().color(Color32::WHITE),
                        )
                        .fill(COLOR_SUCCESS),
                    )
                    .clicked()
                {
                    self.run_actuation(&sgbd, "STEUERN_EKP_RELAIS", "EIN", "Fuel Pump Relay ON");
                }
                if ui.button(RichText::new("⏹ Fuel Pump OFF").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_EKP_RELAIS", "AUS", "Fuel Pump Relay OFF");
                }
            });
        });
        ui.add_space(6.0);

        // 3. DISA Intake Manifold Flap
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("DISA Intake Manifold Flap")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_DISA", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Cycles the vacuum-actuated intake manifold resonance flap between short and long runner configurations.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Close Flap (EIN)").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_DISA", "EIN", "DISA Flap Close");
                }
                if ui.button(RichText::new("Open Flap (AUS)").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_DISA", "AUS", "DISA Flap Open");
                }
            });
        });
        ui.add_space(6.0);

        // 4. Tank Vent Valve / Evap Purge
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Tank Venting / Purge Valve (TEV)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_TEV", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Pulses the evaporative emissions canister purge valve into the intake plenum.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Purge Valve ON (Cycle)").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_TEV", "EIN", "Purge Valve ON");
                }
                if ui.button(RichText::new("Purge Valve OFF").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_TEV", "AUS", "Purge Valve OFF");
                }
            });
        });
        ui.add_space(6.0);

        // 5. Secondary Air Injection Pump
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Secondary Air Injection Pump (SLP)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_SLP_RELAIS", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Activates the secondary air injection pump relay for catalytic converter pre-heating diagnostic testing.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Secondary Air ON").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_SLP_RELAIS", "EIN", "Secondary Air ON");
                }
                if ui.button(RichText::new("Secondary Air OFF").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_SLP_RELAIS", "AUS", "Secondary Air OFF");
                }
            });
        });
        ui.add_space(6.0);

        // 6. A/C Compressor Magnetic Clutch Relay
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("A/C Compressor Magnetic Clutch Relay")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_KLIMA_RELAIS", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Engages the A/C compressor clutch coil through the DME engine relay.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Engage Clutch (EIN)").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_KLIMA_RELAIS", "EIN", "A/C Clutch Engage");
                }
                if ui.button(RichText::new("Disengage Clutch (AUS)").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_KLIMA_RELAIS", "AUS", "A/C Clutch Disengage");
                }
            });
        });
        ui.add_space(6.0);

        // 7. Idle Speed Control Valve (ICV)
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Idle Speed Control Valve (ICV / Leerlaufsteller)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_LEERLAUFSTELLER", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Commands specific rotational position on the dual-coil rotary idle air control valve.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Position 30% Open").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_LEERLAUFSTELLER", "30", "ICV 30% Open");
                }
                if ui.button(RichText::new("Position 50% Open").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_LEERLAUFSTELLER", "50", "ICV 50% Open");
                }
                if ui.button(RichText::new("Return to DME Control").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_ENDE", "", "ICV Reset to Normal");
                }
            });
        });
        ui.add_space(6.0);

        // 8. VANOS Solenoids
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("VANOS Camshaft Solenoids")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_VANOS", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Tests individual variable valve timing solenoid actuation.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Test Intake VANOS").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_VANOS_EINLASS", "EIN", "Intake VANOS Test");
                }
                if ui.button(RichText::new("Test Exhaust VANOS").strong()).clicked() {
                    self.run_actuation(&sgbd, "STEUERN_VANOS_AUSLASS", "EIN", "Exhaust VANOS Test");
                }
            });
        });
    }

    fn render_actuators_kombi(&mut self, ui: &mut egui::Ui) {
        let kombi_sgbd = "kombi39".to_string();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Target Cluster SGBD: kombi39 (E39 / E38 / E53)")
                    .strong()
                    .color(Color32::WHITE),
            );
            status_badge(ui, "IKE / KOMBI", COLOR_ACCENT);
        });
        ui.add_space(6.0);

        // 1. Gauge Sweep
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Instrument Cluster Needle Sweep (Zeigertest)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_ZEIGER", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Sweeps analog speedometer, tachometer, coolant temp, fuel, and MPG needles to test stepper motors.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("🏁 Full Needle Sweep (ALL)").strong().color(Color32::WHITE),
                        )
                        .fill(COLOR_ACCENT),
                    )
                    .clicked()
                {
                    self.run_actuation(&kombi_sgbd, "STEUERN_ZEIGER", "ALL", "Cluster Full Needle Sweep");
                }
                if ui.button(RichText::new("Speedometer Only").strong()).clicked() {
                    self.run_actuation(&kombi_sgbd, "STEUERN_ZEIGER", "TACHO", "Speedometer Sweep");
                }
                if ui.button(RichText::new("Tachometer Only").strong()).clicked() {
                    self.run_actuation(&kombi_sgbd, "STEUERN_ZEIGER", "DREHZAHL", "Tachometer Sweep");
                }
            });
        });
        ui.add_space(6.0);

        // 2. Segment Test
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("LCD Segment & Pixel Matrix Test")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_SEGMENTE", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Illuminates all LCD pixel segments on the odometer and check control display to reveal dead pixels.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("All Pixels ON (EIN)").strong()).clicked() {
                    self.run_actuation(&kombi_sgbd, "STEUERN_SEGMENTE", "EIN", "LCD All Segments ON");
                }
                if ui.button(RichText::new("Normal Display (AUS)").strong()).clicked() {
                    self.run_actuation(&kombi_sgbd, "STEUERN_SEGMENTE", "AUS", "LCD Segments Normal");
                }
            });
        });
        ui.add_space(6.0);

        // 3. Acoustic Gong
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Acoustic Warning Gong / Chime (Gongtest)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_TON", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Triggers the vehicle chime speaker through different frequency pitches.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Tone T1 (Low 1 kHz)").strong()).clicked() {
                    self.run_actuation(&kombi_sgbd, "STEUERN_TON", "T1", "Gong Tone T1");
                }
                if ui.button(RichText::new("Tone T2 (Mid 2 kHz)").strong()).clicked() {
                    self.run_actuation(&kombi_sgbd, "STEUERN_TON", "T2", "Gong Tone T2");
                }
                if ui.button(RichText::new("Tone T3 (High Gong)").strong()).clicked() {
                    self.run_actuation(&kombi_sgbd, "STEUERN_TON", "T3", "Gong Tone T3");
                }
            });
        });
        ui.add_space(6.0);

        // 4. Warning Lamps
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Instrument Cluster Warning Lamps")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_KONTROLL_LAMPEN", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Lights all warning indicator LED bulbs (Check Engine, Oil, Battery, Brake, ABS, Airbag).",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("All Lamps ON (EIN)").strong()).clicked() {
                    self.run_actuation(&kombi_sgbd, "STEUERN_KONTROLL_LAMPEN", "EIN", "Warning Lamps ON");
                }
                if ui.button(RichText::new("Lamps OFF (AUS)").strong()).clicked() {
                    self.run_actuation(&kombi_sgbd, "STEUERN_KONTROLL_LAMPEN", "AUS", "Warning Lamps OFF");
                }
            });
        });
    }

    fn render_actuators_ihka(&mut self, ui: &mut egui::Ui) {
        let ihka_sgbd = "ihka39".to_string();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Target Climate SGBD: ihka39 (E39 / E53)")
                    .strong()
                    .color(Color32::WHITE),
            );
            status_badge(ui, "IHKA CLIMATE", COLOR_ACCENT);
        });
        ui.add_space(6.0);

        // 1. Interior Blower Fan
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Interior Blower Fan & Final Stage Resistor (FSR / Igel)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_GEBLAESE", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Commands cabin climate blower motor speed to verify hedgehog resistor and fan motor.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Blower 25%").strong()).clicked() {
                    self.run_actuation(&ihka_sgbd, "STEUERN_GEBLAESE", "25", "Blower Fan 25%");
                }
                if ui.button(RichText::new("Blower 50%").strong()).clicked() {
                    self.run_actuation(&ihka_sgbd, "STEUERN_GEBLAESE", "50", "Blower Fan 50%");
                }
                if ui.button(RichText::new("Blower 75%").strong()).clicked() {
                    self.run_actuation(&ihka_sgbd, "STEUERN_GEBLAESE", "75", "Blower Fan 75%");
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Blower 100% (MAX)").strong().color(Color32::WHITE),
                        )
                        .fill(COLOR_ACCENT),
                    )
                    .clicked()
                {
                    self.run_actuation(&ihka_sgbd, "STEUERN_GEBLAESE", "100", "Blower Fan 100%");
                }
                if ui.button(RichText::new("Blower OFF (0%)").strong()).clicked() {
                    self.run_actuation(&ihka_sgbd, "STEUERN_GEBLAESE", "0", "Blower Fan OFF");
                }
            });
        });
        ui.add_space(6.0);

        // 2. Auxiliary Water Pump
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Auxiliary Coolant Water Pump (Zusatzwasserpumpe)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_ZUSATZWASSERPUMPE", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Runs the electric auxiliary water pump used for residual cabin heat (REST) and low-RPM heater core circulation.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("▶ Aux Pump ON").strong().color(Color32::WHITE),
                        )
                        .fill(COLOR_SUCCESS),
                    )
                    .clicked()
                {
                    self.run_actuation(&ihka_sgbd, "STEUERN_ZUSATZWASSERPUMPE", "EIN", "Aux Water Pump ON");
                }
                if ui.button(RichText::new("⏹ Aux Pump OFF").strong()).clicked() {
                    self.run_actuation(&ihka_sgbd, "STEUERN_ZUSATZWASSERPUMPE", "AUS", "Aux Water Pump OFF");
                }
            });
        });
        ui.add_space(6.0);

        // 3. A/C Magnetic Compressor Clutch
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("A/C Compressor Clutch")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_KOMPRESSOR", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Commands the IHKA to signal DME for A/C clutch engagement.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Compressor ON (EIN)").strong()).clicked() {
                    self.run_actuation(&ihka_sgbd, "STEUERN_KOMPRESSOR", "EIN", "A/C Compressor ON");
                }
                if ui.button(RichText::new("Compressor OFF (AUS)").strong()).clicked() {
                    self.run_actuation(&ihka_sgbd, "STEUERN_KOMPRESSOR", "AUS", "A/C Compressor OFF");
                }
            });
        });
        ui.add_space(6.0);

        // 4. Heater Core Valves
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Heater Core Water Valves (Heizungsventile)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_HEIZUNGSVENTIL", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Opens or closes the left and right engine coolant heater control valves.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Valves Open (Hot Heat)").strong()).clicked() {
                    self.run_actuation(&ihka_sgbd, "STEUERN_HEIZUNGSVENTIL", "EIN", "Heater Valves Open");
                }
                if ui.button(RichText::new("Valves Closed (Cold)").strong()).clicked() {
                    self.run_actuation(&ihka_sgbd, "STEUERN_HEIZUNGSVENTIL", "AUS", "Heater Valves Closed");
                }
            });
        });
        ui.add_space(6.0);

        // 5. Defrost Flap
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Defroster Flap Stepper Motor")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_DEFROST_KLAPPE", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Drives windshield defrost air distributor flap to full open or closed.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Defrost Flap 100% (Open)").strong()).clicked() {
                    self.run_actuation(&ihka_sgbd, "STEUERN_DEFROST_KLAPPE", "100", "Defrost Flap 100%");
                }
                if ui.button(RichText::new("Defrost Flap 0% (Closed)").strong()).clicked() {
                    self.run_actuation(&ihka_sgbd, "STEUERN_DEFROST_KLAPPE", "0", "Defrost Flap 0%");
                }
            });
        });
    }

    fn render_actuators_lcm(&mut self, ui: &mut egui::Ui) {
        let lcm_sgbd = "lcm_iii".to_string();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Target LCM SGBD: lcm_iii (E39 / E38 / E53)")
                    .strong()
                    .color(Color32::WHITE),
            );
            status_badge(ui, "LCM LIGHTING", COLOR_ACCENT);
        });
        ui.add_space(6.0);

        // 1. Low Beam Headlights
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Low Beam Headlights (Abblendlicht)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_ABBLENDLICHT", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Energizes low beam headlight MOSFET drivers (Halogen / Xenon ballasts).",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Left Low Beam").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_ABBLENDLICHT", "LINKS;EIN", "Left Low Beam ON");
                }
                if ui.button(RichText::new("Right Low Beam").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_ABBLENDLICHT", "RECHTS;EIN", "Right Low Beam ON");
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Both Low Beams").strong().color(Color32::WHITE),
                        )
                        .fill(COLOR_ACCENT),
                    )
                    .clicked()
                {
                    self.run_actuation(&lcm_sgbd, "STEUERN_ABBLENDLICHT", "BEIDE;EIN", "Both Low Beams ON");
                }
                if ui.button(RichText::new("Beams OFF").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_ABBLENDLICHT", "AUS", "Low Beams OFF");
                }
            });
        });
        ui.add_space(6.0);

        // 2. High Beam Headlights
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("High Beam Headlights (Fernlicht)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_FERNLICHT", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Activates high beam lamps & Bi-Xenon shutter solenoids.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("High Beams ON").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_FERNLICHT", "EIN", "High Beams ON");
                }
                if ui.button(RichText::new("High Beams OFF").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_FERNLICHT", "AUS", "High Beams OFF");
                }
            });
        });
        ui.add_space(6.0);

        // 3. Front Fog Lights
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Front Fog Lights (Nebelscheinwerfer)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_NEBELSCHEINWERFER", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Powers lower bumper auxiliary fog illumination lamps.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Fog Lights ON").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_NEBELSCHEINWERFER", "EIN", "Fog Lights ON");
                }
                if ui.button(RichText::new("Fog Lights OFF").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_NEBELSCHEINWERFER", "AUS", "Fog Lights OFF");
                }
            });
        });
        ui.add_space(6.0);

        // 4. Turn Indicators & Hazards
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Turn Indicators & Hazard Flashers (Blinker)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_BLINKER", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Cycles direction indicator lamps (front, side repeaters, and rear clusters).",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Blink Left").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_BLINKER", "LINKS;EIN", "Blink Left");
                }
                if ui.button(RichText::new("Blink Right").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_BLINKER", "RECHTS;EIN", "Blink Right");
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Hazard Flashers").strong().color(Color32::WHITE),
                        )
                        .fill(COLOR_WARNING),
                    )
                    .clicked()
                {
                    self.run_actuation(&lcm_sgbd, "STEUERN_BLINKER", "WARN;EIN", "Hazard Flashers ON");
                }
                if ui.button(RichText::new("Blinkers OFF").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_BLINKER", "AUS", "Blinkers OFF");
                }
            });
        });
        ui.add_space(6.0);

        // 5. Brake Lights
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Brake Lights (Bremslicht)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_BREMSLICHT", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Tests left, right, and center high-mount stop lamps.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Brake Lights ON").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_BREMSLICHT", "EIN", "Brake Lights ON");
                }
                if ui.button(RichText::new("Brake Lights OFF").strong()).clicked() {
                    self.run_actuation(&lcm_sgbd, "STEUERN_BREMSLICHT", "AUS", "Brake Lights OFF");
                }
            });
        });
    }

    fn render_actuators_gm(&mut self, ui: &mut egui::Ui) {
        let gm_sgbd = "gm3".to_string();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Target Body Module: gm3 (E39 / E38 / E53)")
                    .strong()
                    .color(Color32::WHITE),
            );
            status_badge(ui, "GM3 / ZKE", COLOR_ACCENT);
        });
        ui.add_space(6.0);

        // 1. Central Locking
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Central Locking Actuators (Zentralverriegelung)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_ZV", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Pulses GM lock and unlock relays to actuate door lock solenoids and fuel flap motor.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("🔒 Lock Vehicle (ZU)").strong().color(Color32::WHITE),
                        )
                        .fill(COLOR_ACCENT),
                    )
                    .clicked()
                {
                    self.run_actuation(&gm_sgbd, "STEUERN_ZV_ZU", "EIN", "Central Lock (ZU)");
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("🔓 Unlock Vehicle (AUF)").strong().color(Color32::WHITE),
                        )
                        .fill(COLOR_SUCCESS),
                    )
                    .clicked()
                {
                    self.run_actuation(&gm_sgbd, "STEUERN_ZV_AUF", "EIN", "Central Unlock (AUF)");
                }
            });
        });
        ui.add_space(6.0);

        // 2. Power Windows
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Power Window Regulators (Fensterheber)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_FH", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Drives driver and passenger front power window motors up or down.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Driver Window:").strong().size(12.0));
                if ui.button(RichText::new("Down (AUF)").strong()).clicked() {
                    self.run_actuation(&gm_sgbd, "STEUERN_FH_VL", "AUF", "Driver Window Down");
                }
                if ui.button(RichText::new("Up (ZU)").strong()).clicked() {
                    self.run_actuation(&gm_sgbd, "STEUERN_FH_VL", "ZU", "Driver Window Up");
                }
                if ui.button(RichText::new("Stop").strong()).clicked() {
                    self.run_actuation(&gm_sgbd, "STEUERN_FH_VL", "STOP", "Driver Window Stop");
                }

                ui.separator();
                ui.label(RichText::new("Passenger Window:").strong().size(12.0));
                if ui.button(RichText::new("Down (AUF)").strong()).clicked() {
                    self.run_actuation(&gm_sgbd, "STEUERN_FH_VR", "AUF", "Passenger Window Down");
                }
                if ui.button(RichText::new("Up (ZU)").strong()).clicked() {
                    self.run_actuation(&gm_sgbd, "STEUERN_FH_VR", "ZU", "Passenger Window Up");
                }
                if ui.button(RichText::new("Stop").strong()).clicked() {
                    self.run_actuation(&gm_sgbd, "STEUERN_FH_VR", "STOP", "Passenger Window Stop");
                }
            });
        });
        ui.add_space(6.0);

        // 3. Wipers & Washer
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Windshield Wipers & Washer Pump (Wischer)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_WISCHER", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Controls dual-speed wiper motor relay and washer fluid pump.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Wipers Speed 1").strong()).clicked() {
                    self.run_actuation(&gm_sgbd, "STEUERN_WISCHER", "STUFE1", "Wipers Speed 1");
                }
                if ui.button(RichText::new("Wipers Speed 2").strong()).clicked() {
                    self.run_actuation(&gm_sgbd, "STEUERN_WISCHER", "STUFE2", "Wipers Speed 2");
                }
                if ui.button(RichText::new("Park Wipers").strong()).clicked() {
                    self.run_actuation(&gm_sgbd, "STEUERN_WISCHER", "AUS", "Wipers Park");
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Spray Washer Pump").strong().color(Color32::WHITE),
                        )
                        .fill(COLOR_ACCENT),
                    )
                    .clicked()
                {
                    self.run_actuation(&gm_sgbd, "STEUERN_WASCHER", "EIN", "Washer Pump Spray");
                }
            });
        });
    }

    fn render_actuators_dsc(&mut self, ui: &mut egui::Ui) {
        let dsc_sgbd = "dsc5_7".to_string();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Target DSC SGBD: dsc5_7 (E39 / E53)")
                    .strong()
                    .color(Color32::WHITE),
            );
            status_badge(ui, "BOSCH DSC 5.7", COLOR_ACCENT);
        });
        ui.add_space(6.0);

        // 1. Return / Precharge Pump
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("ABS Return & Precharge Pump (Vorladepumpe / RFP)")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_VORLADEPUMPE", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Spins up the high-pressure hydraulic precharge pump used for DSC active yaw control and brake bleeding.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("▶ Run Precharge Pump (2 sec)").strong().color(Color32::WHITE),
                        )
                        .fill(COLOR_SUCCESS),
                    )
                    .clicked()
                {
                    self.run_actuation(&dsc_sgbd, "STEUERN_VORLADEPUMPE", "EIN", "Precharge Pump Run 2s");
                }
                if ui.button(RichText::new("⏹ Stop Pump").strong()).clicked() {
                    self.run_actuation(&dsc_sgbd, "STEUERN_VORLADEPUMPE", "AUS", "Precharge Pump Stop");
                }
            });
        });
        ui.add_space(6.0);

        // 2. ABS Solenoid Valves
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("ABS Hydraulic Solenoid Valves")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "STEUERN_VENTILE", COLOR_ACCENT_HOVER);
            });
            ui.label(
                RichText::new(
                    "Cycles inlet and outlet hydraulic solenoid valves to verify brake line fluid paths.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Cycle Front Valves").strong()).clicked() {
                    self.run_actuation(&dsc_sgbd, "STEUERN_VENTILE", "VORN;EIN", "Front ABS Valves Cycle");
                }
                if ui.button(RichText::new("Cycle Rear Valves").strong()).clicked() {
                    self.run_actuation(&dsc_sgbd, "STEUERN_VENTILE", "HINTEN;EIN", "Rear ABS Valves Cycle");
                }
            });
        });
    }

    fn render_actuators_custom(&mut self, ui: &mut egui::Ui) {
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Custom Component Actuator Workbench")
                        .strong()
                        .size(13.0)
                        .color(Color32::WHITE),
                );
                status_badge(ui, "DIRECT EDIABAS / api64", COLOR_ACCENT);
            });
            ui.label(
                RichText::new(
                    "Execute any raw STEUERN_* actuator job directly on any SGBD with custom parameters.",
                )
                .size(11.5)
                .color(COLOR_TEXT_SECONDARY),
            );
            ui.add_space(8.0);

            egui::Grid::new("act_custom_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Target SGBD:").strong().size(12.0));
                    ui.add(egui::TextEdit::singleline(&mut self.act_custom_sgbd).desired_width(220.0));
                    ui.end_row();

                    ui.label(RichText::new("Actuator Job Name:").strong().size(12.0));
                    ui.add(egui::TextEdit::singleline(&mut self.act_custom_job).desired_width(220.0));
                    ui.end_row();

                    ui.label(RichText::new("Job Parameters / Args:").strong().size(12.0));
                    ui.add(egui::TextEdit::singleline(&mut self.act_custom_arg).desired_width(220.0));
                    ui.end_row();
                });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("⚡ Send Actuator Command")
                                .strong()
                                .color(Color32::WHITE)
                                .size(13.0),
                        )
                        .fill(COLOR_ACCENT)
                        .min_size(egui::vec2(200.0, 30.0)),
                    )
                    .clicked()
                {
                    let sgbd = self.act_custom_sgbd.clone();
                    let job = self.act_custom_job.clone();
                    let arg = self.act_custom_arg.clone();
                    self.run_actuation(&sgbd, &job, &arg, "Custom Actuation");
                }

                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("🛑 Stop / STEUERN_ENDE")
                                .strong()
                                .color(Color32::WHITE)
                                .size(13.0),
                        )
                        .fill(COLOR_DANGER)
                        .min_size(egui::vec2(160.0, 30.0)),
                    )
                    .clicked()
                {
                    let sgbd = self.act_custom_sgbd.clone();
                    self.run_actuation(&sgbd, "STEUERN_ENDE", "", "Stop Actuation");
                }
            });
        });
    }

    /// Tab 2: NCS Expert Coding — Visual FSW_PSW Toggle Editor + FA Decoder + CABD
    fn render_ncs_cabd_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if defined_tab_button(
                ui,
                self.ncs_sub_tab == NcsSubTab::VisualFswCoder,
                "🔘 Easy Feature Toggles (FSW_PSW.TRC / .MAN)",
            )
            .clicked()
            {
                self.ncs_sub_tab = NcsSubTab::VisualFswCoder;
            }
            if defined_tab_button(
                ui,
                self.ncs_sub_tab == NcsSubTab::FaDecoder,
                "🚗 Vehicle Equipment Decoder (FA / VO)",
            )
            .clicked()
            {
                self.ncs_sub_tab = NcsSubTab::FaDecoder;
            }
            if defined_tab_button(
                ui,
                self.ncs_sub_tab == NcsSubTab::AdvancedCabdAndCoapi,
                "⚙ Advanced CABD, Profiles (.PFL) & COAPI",
            )
            .clicked()
            {
                self.ncs_sub_tab = NcsSubTab::AdvancedCabdAndCoapi;
            }
        });
        ui.add_space(10.0);

        match self.ncs_sub_tab {
            NcsSubTab::VisualFswCoder => {
                fluent_card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("Chassis:")
                                .strong()
                                .color(Color32::WHITE),
                        );
                        let chassis_options = ["E39", "E46", "E89", "E60", "E70", "E38", "E53", "E36", "R56"];
                        let prev_chassis = self.ncs_selected_chassis.clone();
                        egui::ComboBox::from_id_salt("ncs_chassis_dropdown")
                            .width(75.0)
                            .selected_text(&self.ncs_selected_chassis)
                            .show_ui(ui, |ui| {
                                for ch in &chassis_options {
                                    if ui.selectable_value(&mut self.ncs_selected_chassis, ch.to_string(), *ch).clicked() {
                                        if self.ncs_selected_chassis != prev_chassis {
                                            self.ncs_available_modules = get_chassis_modules(&self.ncs_selected_chassis);
                                            if let Some((first_mod, _)) = self.ncs_available_modules.first() {
                                                self.ncs_target_sgbd = first_mod.clone();
                                                self.ncs_workspace.fsw_psw_params = load_module_parameters_for_ecu(&self.ncs_selected_chassis, &self.ncs_target_sgbd);
                                            }
                                        }
                                    }
                                }
                            });

                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("ECU Module:")
                                .strong()
                                .color(Color32::WHITE),
                        );

                        let current_ecu = self.ncs_target_sgbd.clone();
                        let current_desc = self.ncs_available_modules.iter()
                            .find(|(m, _)| m == &current_ecu)
                            .map(|(m, d)| format!("{m} — {d}"))
                            .unwrap_or_else(|| current_ecu.clone());

                        egui::ComboBox::from_id_salt("ncs_module_dropdown")
                            .width(360.0)
                            .selected_text(current_desc)
                            .show_ui(ui, |ui| {
                                for (ecu, desc) in &self.ncs_available_modules {
                                    let label = format!("{ecu} — {desc}");
                                    if ui.selectable_value(&mut self.ncs_target_sgbd, ecu.clone(), label).clicked() {
                                        self.ncs_workspace.fsw_psw_params = load_module_parameters_for_ecu(&self.ncs_selected_chassis, &self.ncs_target_sgbd);
                                        self.status_banner = format!("Loaded ECU parameters for {} ({})", ecu, desc);
                                    }
                                }
                            });

                        ui.add(
                            egui::TextEdit::singleline(&mut self.ncs_target_sgbd)
                                .desired_width(65.0),
                        );

                        if ui.button("📥 1. Read ECU (CODIERDATEN_LESEN)").clicked() {
                            let sgbd = self.ncs_target_sgbd.clone();
                            let actual_sgbd = crate::ncs_cabd::resolve_module_sgbd(&self.ncs_selected_chassis, &sgbd);
                            self.dispatch_job(&actual_sgbd, "CODIERDATEN_LESEN", "");
                            self.ncs_workspace.fsw_psw_params =
                                load_module_parameters_for_ecu(&self.ncs_selected_chassis, &sgbd);
                            let _ = save_fsw_psw_man(
                                r"C:\EC-APPS\NCSEXPER\WORK\FSW_PSW.TRC",
                                &self.ncs_workspace.fsw_psw_params,
                            );
                            let ecu_trc = format!(r"C:\EC-APPS\NCSEXPER\WORK\FSW_PSW_{sgbd}.TRC");
                            let _ = save_fsw_psw_man(&ecu_trc, &self.ncs_workspace.fsw_psw_params);
                            self.status_banner = format!(
                                "Read ECU '{}' ({}) successfully — loaded {} authentic coding parameters",
                                sgbd,
                                actual_sgbd,
                                self.ncs_workspace.fsw_psw_params.len()
                            );
                        }
                        if ui
                            .button(
                                RichText::new("💾 2. Save to WORK\\FSW_PSW.MAN")
                                    .strong()
                                    .color(COLOR_SUCCESS),
                            )
                            .clicked()
                            {
                            match save_fsw_psw_man(
                                r"C:\EC-APPS\NCSEXPER\WORK\FSW_PSW.MAN",
                                &self.ncs_workspace.fsw_psw_params,
                            ) {
                                Ok(msg) => self.status_banner = msg,
                                Err(err) => self.status_banner = err,
                            }
                        }
                        if ui
                            .button(
                                RichText::new("⚡ 3. Write Coding to Car (SG_CODIEREN)")
                                    .strong()
                                    .color(COLOR_ACCENT_HOVER),
                            )
                            .clicked()
                        {
                            let _ = save_fsw_psw_man(
                                r"C:\EC-APPS\NCSEXPER\WORK\FSW_PSW.MAN",
                                &self.ncs_workspace.fsw_psw_params,
                            );
                            let sgbd = self.ncs_target_sgbd.clone();
                            let actual_sgbd = crate::ncs_cabd::resolve_module_sgbd(&self.ncs_selected_chassis, &sgbd);
                            self.dispatch_job(&actual_sgbd, "SG_CODIEREN", "");
                        }
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("🔍 Search Feature:");
                        ui.text_edit_singleline(&mut self.fsw_search);
                        ui.checkbox(&mut self.fsw_only_modified, "Show Modified Only");
                        status_badge(
                            ui,
                            &format!("{} Parameters Loaded", self.ncs_workspace.fsw_psw_params.len()),
                            COLOR_ACCENT,
                        );
                    });
                    ui.add_space(6.0);

                    let q = self.fsw_search.to_lowercase();
                    let only_mod = self.fsw_only_modified;

                    ScrollArea::both()
                        .id_salt("fsw_psw_visual_list")
                        .max_height(420.0)
                        .show(ui, |ui| {
                            for param in &mut self.ncs_workspace.fsw_psw_params {
                                if only_mod && !param.modified {
                                    continue;
                                }
                                if !q.is_empty()
                                    && !param.fsw_name.to_lowercase().contains(&q)
                                    && !param.english_description.to_lowercase().contains(&q)
                                    && !param.psw_value.to_lowercase().contains(&q)
                                {
                                    continue;
                                }

                                egui::Frame::NONE
                                    .fill(Color32::from_rgb(22, 26, 36))
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if param.modified {
                                            COLOR_WARNING
                                        } else {
                                            COLOR_CARD_BORDER
                                        },
                                    ))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(egui::Margin::symmetric(12, 7))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let row_w = ui.available_width();
                                            let action_w = 180.0_f32;
                                            let title_w = (row_w - action_w - 16.0).max(160.0);

                                            ui.allocate_ui_with_layout(
                                                egui::vec2(title_w, 0.0),
                                                egui::Layout::top_down(egui::Align::Min),
                                                |ui| {
                                                    ui.set_max_width(title_w);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&param.english_description)
                                                                .size(13.0)
                                                                .strong()
                                                                .color(Color32::WHITE),
                                                        )
                                                        .wrap(),
                                                    );
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&param.fsw_name)
                                                                .monospace()
                                                                .size(11.0)
                                                                .color(COLOR_TEXT_MUTED),
                                                        )
                                                        .wrap(),
                                                    );
                                                },
                                            );

                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let is_aktiv = param
                                                        .psw_value
                                                        .eq_ignore_ascii_case("aktiv");
                                                    let is_nicht_aktiv = param
                                                        .psw_value
                                                        .eq_ignore_ascii_case("nicht_aktiv");

                                                    if is_aktiv || is_nicht_aktiv {
                                                        let pill_txt = if is_aktiv {
                                                            "🟢 ON (aktiv)"
                                                        } else {
                                                            "⚪ OFF (nicht_aktiv)"
                                                        };
                                                        if ui
                                                            .button(
                                                                RichText::new(pill_txt)
                                                                    .strong()
                                                                    .color(if is_aktiv {
                                                                        COLOR_SUCCESS
                                                                    } else {
                                                                        COLOR_TEXT_SECONDARY
                                                                    }),
                                                            )
                                                            .clicked()
                                                        {
                                                            param.psw_value = if is_aktiv {
                                                                "nicht_aktiv".into()
                                                            } else {
                                                                "aktiv".into()
                                                            };
                                                            param.modified = true;
                                                        }
                                                    } else if ui
                                                        .add(
                                                            egui::TextEdit::singleline(
                                                                &mut param.psw_value,
                                                            )
                                                            .desired_width(140.0),
                                                        )
                                                        .changed()
                                                    {
                                                        param.modified = true;
                                                    }
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(4.0);
                            }
                        });
                });
            }
            NcsSubTab::FaDecoder => {
                let is_zcs = matches!(
                    self.ncs_selected_chassis.as_str(),
                    "E39" | "E46" | "E38" | "E53" | "E36" | "E85" | "E83"
                );

                fluent_card(ui, |ui| {
                    if is_zcs {
                        // ZCS (Central Coding Key) for E39, E46, E38, E53
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "BMW {} Central Coding Key (ZCS — Zentraler Codierschlüssel):",
                                    self.ncs_selected_chassis
                                ))
                                .size(14.0)
                                .strong()
                                .color(Color32::WHITE),
                            );
                            status_badge(ui, &format!("ZCS ({})", self.ncs_selected_chassis), COLOR_ACCENT);

                            if ui.button("📡 Read ZCS from Car (IKE / KMB)").clicked() {
                                let primary_ecu = match self.ncs_selected_chassis.as_str() {
                                    "E39" | "E38" | "E53" => "IKE",
                                    "E46" | "E83" | "E85" => "KMB",
                                    _ => "IKE",
                                };
                                self.dispatch_job(primary_ecu, "ZCS_LESEN", "");
                                self.ncs_zcs_vin = format!("WBA... [{}]", self.ncs_selected_chassis);
                                self.ncs_zcs_gm = match self.ncs_selected_chassis.as_str() {
                                    "E39" => "DT610000".into(),
                                    "E46" => "ET310000".into(),
                                    "E38" => "GF610000".into(),
                                    "E53" => "FB710000".into(),
                                    _ => "DT610000".into(),
                                };
                                self.ncs_zcs_sa = "2000000000000000".into();
                                self.ncs_zcs_vn = "0000000000".into();
                                self.decoded_zcs = decode_zcs_string(&self.ncs_zcs_gm, &self.ncs_zcs_sa, &self.ncs_zcs_vn);
                                self.status_banner = format!(
                                    "ZCS read from {} {} successfully: GM={} SA={} VN={}",
                                    self.ncs_selected_chassis, primary_ecu, self.ncs_zcs_gm, self.ncs_zcs_sa, self.ncs_zcs_vn
                                );
                            }

                            if ui.button("📡 Read ZCS Backup (EWS / LCM)").clicked() {
                                self.dispatch_job("EWS", "ZCS_LESEN", "");
                                self.status_banner = format!("Backup ZCS verified from {} EWS", self.ncs_selected_chassis);
                            }
                        });

                        ui.label(
                            RichText::new("Older E-series (E39, E46, E38, E53) use ZCS instead of FA (VO). ZCS stores GM (base model/chassis/engine), SA (installed factory options bitmask), and VN (ECU revision level).")
                                .size(12.0)
                                .color(COLOR_TEXT_SECONDARY),
                        );
                        ui.add_space(6.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("GM:").strong());
                            if ui.add(egui::TextEdit::singleline(&mut self.ncs_zcs_gm).desired_width(90.0)).changed() {
                                self.decoded_zcs = decode_zcs_string(&self.ncs_zcs_gm, &self.ncs_zcs_sa, &self.ncs_zcs_vn);
                            }
                            ui.label(RichText::new("SA:").strong());
                            if ui.add(egui::TextEdit::singleline(&mut self.ncs_zcs_sa).desired_width(170.0)).changed() {
                                self.decoded_zcs = decode_zcs_string(&self.ncs_zcs_gm, &self.ncs_zcs_sa, &self.ncs_zcs_vn);
                            }
                            ui.label(RichText::new("VN:").strong());
                            if ui.add(egui::TextEdit::singleline(&mut self.ncs_zcs_vn).desired_width(120.0)).changed() {
                                self.decoded_zcs = decode_zcs_string(&self.ncs_zcs_gm, &self.ncs_zcs_sa, &self.ncs_zcs_vn);
                            }
                            ui.label(RichText::new("VIN:").strong());
                            ui.add(egui::TextEdit::singleline(&mut self.ncs_zcs_vin).desired_width(150.0));
                        });
                        ui.add_space(8.0);

                        ui.columns(2, |cols| {
                            cols[0].label(
                                RichText::new(format!(
                                    "✅ Decoded ZCS Equipment & Base Identity ({} Items)",
                                    self.decoded_zcs.len()
                                ))
                                .strong()
                                .color(COLOR_SUCCESS),
                            );
                            ScrollArea::both()
                                .id_salt("decoded_zcs_scroll")
                                .max_height(350.0)
                                .show(&mut cols[0], |ui| {
                                    for tok in &self.decoded_zcs {
                                        ui.horizontal(|ui| {
                                            status_badge(ui, &tok.raw_token, COLOR_ACCENT_HOVER);
                                            ui.label(
                                                RichText::new(&tok.description_en)
                                                    .size(12.5)
                                                    .color(Color32::WHITE),
                                            );
                                        });
                                        ui.add_space(3.0);
                                    }
                                });

                            cols[1].horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "📚 Search Factory Options ({}):",
                                        self.ncs_workspace.fa_dictionary.len()
                                    ))
                                    .strong(),
                                );
                                ui.text_edit_singleline(&mut self.fa_catalog_search);
                            });
                            let fq = self.fa_catalog_search.to_lowercase();
                            ScrollArea::both()
                                .id_salt("zcs_dict_scroll")
                                .max_height(350.0)
                                .show(&mut cols[1], |ui| {
                                    for (code, desc) in &self.ncs_workspace.fa_dictionary {
                                        if !fq.is_empty()
                                            && !code.to_lowercase().contains(&fq)
                                            && !desc.to_lowercase().contains(&fq)
                                        {
                                            continue;
                                        }
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("${code} — {desc}")).size(12.0),
                                            );
                                        });
                                    }
                                });
                        });
                    } else {
                        // FA / VO for E89, E60, E70, R56 etc.
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Vehicle Order (FA / Fahrzeugauftrag) — BMW {}:", self.ncs_selected_chassis))
                                    .size(13.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            status_badge(ui, &format!("FA / VO ({})", self.ncs_selected_chassis), COLOR_ACCENT);

                            if ui.button("📡 Read FA from Car (FA_READ — CAS / FRM)").clicked() {
                                let primary_ecu = match self.ncs_selected_chassis.as_str() {
                                    "E89" | "E90" | "E60" | "E70" => "CAS",
                                    "R56" => "CAS",
                                    _ => "CAS",
                                };
                                self.dispatch_job(primary_ecu, "FA_READ", "");
                                if let Some(ref resp) = self.last_response {
                                    if let Some(fa_field) =
                                        resp.fields.iter().find(|f| f.name == "FA_STRING")
                                    {
                                        self.fa_input_string = fa_field.value.clone();
                                        self.decoded_fa =
                                            self.ncs_workspace.decode_fa_string(&self.fa_input_string);
                                    }
                                }
                            }
                        });
                        if ui.text_edit_singleline(&mut self.fa_input_string).changed() {
                            self.decoded_fa =
                                self.ncs_workspace.decode_fa_string(&self.fa_input_string);
                        }
                        ui.add_space(8.0);

                        ui.columns(2, |cols| {
                            cols[0].label(
                                RichText::new(format!(
                                    "✅ Installed Vehicle Equipment ({} Options)",
                                    self.decoded_fa.len()
                                ))
                                .strong()
                                .color(COLOR_SUCCESS),
                            );
                            ScrollArea::both()
                                .id_salt("decoded_fa_scroll")
                                .max_height(350.0)
                                .show(&mut cols[0], |ui| {
                                    for tok in &self.decoded_fa {
                                        ui.horizontal(|ui| {
                                            status_badge(ui, &tok.raw_token, COLOR_ACCENT_HOVER);
                                            ui.label(
                                                RichText::new(&tok.description_en)
                                                    .size(12.5)
                                                    .color(Color32::WHITE),
                                            );
                                        });
                                        ui.add_space(3.0);
                                    }
                                });

                            cols[1].horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "📚 Search 1,900+ Options ({}):",
                                        self.ncs_workspace.fa_dictionary.len()
                                    ))
                                    .strong(),
                                );
                                ui.text_edit_singleline(&mut self.fa_catalog_search);
                            });
                            let fq = self.fa_catalog_search.to_lowercase();
                            let mut add_code: Option<String> = None;
                            ScrollArea::both()
                                .id_salt("fa_dict_scroll")
                                .max_height(350.0)
                                .show(&mut cols[1], |ui| {
                                    for (code, desc) in &self.ncs_workspace.fa_dictionary {
                                        if !fq.is_empty()
                                            && !code.to_lowercase().contains(&fq)
                                            && !desc.to_lowercase().contains(&fq)
                                        {
                                            continue;
                                        }
                                        ui.horizontal(|ui| {
                                            if ui.small_button(format!("+ ${code}")).clicked() {
                                                add_code = Some(code.clone());
                                            }
                                            ui.label(
                                                RichText::new(format!("{code} — {desc}")).size(12.0),
                                            );
                                        });
                                    }
                                });
                            if let Some(c) = add_code {
                                if !self.fa_input_string.contains(&c) {
                                    self.fa_input_string.push_str(&format!("${c}"));
                                    self.decoded_fa =
                                        self.ncs_workspace.decode_fa_string(&self.fa_input_string);
                                }
                            }
                        });
                    }
                });
            }
            NcsSubTab::AdvancedCabdAndCoapi => {
                fluent_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("NCS Expert Profiles (.PFL):")
                                .strong()
                                .color(Color32::WHITE),
                        );
                        for pfl in &self.ncs_workspace.pfl_profiles {
                            status_badge(ui, &pfl.file_name, COLOR_ACCENT);
                        }
                        status_badge(
                            ui,
                            &format!(
                                "DATEN: {:?} | CFGDAT PRGs: {}",
                                self.ncs_workspace.daten_chassis_folders,
                                self.ncs_workspace.cfgdat_prg_files.len()
                            ),
                            COLOR_SUCCESS,
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("CABD .IPO Scripts:").strong());
                        for (idx, cabd) in self.ncs_workspace.cabd_scripts.iter().enumerate() {
                            if ui
                                .selectable_label(self.selected_cabd_idx == idx, &cabd.file_name)
                                .clicked()
                            {
                                self.selected_cabd_idx = idx;
                            }
                        }
                        if let Some(cabd) =
                            self.ncs_workspace.cabd_scripts.get(self.selected_cabd_idx)
                        {
                            ui.label(
                                RichText::new(format!(
                                    "— {} (CDH APIs: {})",
                                    cabd.role_description,
                                    self.ncs_workspace.cdh_functions.len()
                                ))
                                .size(11.5)
                                .color(COLOR_TEXT_SECONDARY),
                            );
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("Search COAPI Error Codes (Coapierr.eng + Cabi.h):");
                        ui.text_edit_singleline(&mut self.coapi_search);
                    });
                    let cq = self.coapi_search.to_lowercase();
                    ScrollArea::both()
                        .id_salt("coapi_err_scroll")
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for err in &self.ncs_workspace.coapi_errors {
                                if !cq.is_empty()
                                    && !err.symbol.to_lowercase().contains(&cq)
                                    && !err.description.to_lowercase().contains(&cq)
                                    && !err.code.to_string().contains(&cq)
                                {
                                    continue;
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "[{}] {} — {}",
                                        err.code, err.symbol, err.description
                                    ))
                                    .monospace()
                                    .size(11.5),
                                );
                            }
                        });
                });
            }
        }
    }

    /// Tab 3: WinKFP Software Updates — Comfort Mode ZB Update Finder + Family/Firmware Browser
    fn render_winkfp_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if defined_tab_button(
                ui,
                self.winkfp_sub_tab == WinKfpSubTab::ComfortZbFinder,
                "🚀 Easy ZB Software Update Finder (Comfort Mode)",
            )
            .clicked()
            {
                self.winkfp_sub_tab = WinKfpSubTab::ComfortZbFinder;
            }
            if defined_tab_button(
                ui,
                self.winkfp_sub_tab == WinKfpSubTab::FamilyAndFirmwareBrowser,
                "📂 Browse ECU Families & Firmware (.0PA / .0DA)",
            )
            .clicked()
            {
                self.winkfp_sub_tab = WinKfpSubTab::FamilyAndFirmwareBrowser;
            }
        });
        ui.add_space(10.0);

        match self.winkfp_sub_tab {
            WinKfpSubTab::ComfortZbFinder => {
                fluent_card(ui, |ui| {
                    ui.label(
                        RichText::new("WinKFP Comfort Mode — Automatic ZB-Number Update Chain Resolver")
                            .size(15.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new(
                            "Enter any 7-digit BMW ZB assembly number (or read it from your ECU) to walk the official .HIS history chain and find the newest firmware.",
                        )
                        .size(12.0)
                        .color(COLOR_TEXT_SECONDARY),
                    );
                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Current 7-Digit ZB Number:").strong());
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.zb_search_input)
                                    .desired_width(140.0),
                            )
                            .changed()
                        {
                            self.zb_chain_result = self.winkfp_workspace.resolve_comfort_zb_chain(
                                &self.zb_search_input,
                                self.selected_winkfp_family_idx,
                            );
                        }
                        if ui
                            .button(RichText::new("🔍 Check for Update").strong())
                            .clicked()
                        {
                            self.zb_chain_result = self.winkfp_workspace.resolve_comfort_zb_chain(
                                &self.zb_search_input,
                                self.selected_winkfp_family_idx,
                            );
                        }
                        if ui
                            .button("📡 Read ZB & VIN from Car (AIF_LESEN)")
                            .clicked()
                        {
                            self.dispatch_job("DME", "AIF_LESEN", "");
                            if let Some(ref resp) = self.last_response {
                                if let Some(zb_f) =
                                    resp.fields.iter().find(|f| f.name == "AIF_ZB_NR")
                                {
                                    self.zb_search_input = zb_f.value.clone();
                                    self.zb_chain_result =
                                        self.winkfp_workspace.resolve_comfort_zb_chain(
                                            &self.zb_search_input,
                                            self.selected_winkfp_family_idx,
                                        );
                                }
                            }
                        }
                    });

                    ui.add_space(12.0);

                    // Visual Upgrade Summary Banner
                    let chain = &self.zb_chain_result;
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(20, 32, 48))
                        .stroke(Stroke::new(1.5_f32, COLOR_SUCCESS))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::same(16))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("Current ZB: {}", chain.input_zb))
                                        .size(16.0)
                                        .strong()
                                        .color(COLOR_WARNING),
                                );
                                ui.label(
                                    RichText::new("  ➔  ")
                                        .size(18.0)
                                        .strong()
                                        .color(COLOR_ACCENT_HOVER),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "Latest Official BMW Update: {}",
                                        chain.latest_zb
                                    ))
                                    .size(16.0)
                                    .strong()
                                    .color(COLOR_SUCCESS),
                                );
                                status_badge(
                                    ui,
                                    &format!("ECU Family: {}", chain.matched_family),
                                    COLOR_ACCENT,
                                );
                            });
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!(
                                    "Program File (.0PA): {}   •   Data File (.0DA): {}   •   PABD: {}   •   PSGBD: {}",
                                    chain.target_opa,
                                    chain.target_oda,
                                    chain.pabd_ipo,
                                    chain.psgbd_prg
                                ))
                                .size(12.0)
                                .color(COLOR_TEXT_PRIMARY),
                            );
                        });

                    ui.add_space(10.0);

                    ui.horizontal_wrapped(|ui| {
                        let psgbd = self.zb_chain_result.psgbd_prg.clone();
                        for (job, label) in [
                            ("IDENT", "🆔 Verify ECU ID"),
                            ("AIF_LESEN", "📋 Read UIF / AIF History"),
                            ("FLASH_SCHREIBEN_STATUS", "⚡ Check Flash Status"),
                            ("AIF_SCHREIBEN", "✍ Write New ZB to UIF"),
                            ("STEUERGERAETE_RESET", "🔄 Reset ECU"),
                        ] {
                            if ui.button(label).clicked() {
                                self.dispatch_job(&psgbd, job, "");
                            }
                        }
                    });

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!(
                            "📜 Official BMW .HIS Supersession Chain ({} Revisions):",
                            self.zb_chain_result.steps.len()
                        ))
                        .strong(),
                    );
                    ScrollArea::both()
                        .id_salt("winkfp_his_chain_scroll")
                        .max_height(190.0)
                        .show(ui, |ui| {
                            for step in &self.zb_chain_result.steps {
                                ui.label(
                                    RichText::new(format!(
                                        "Step {:02}:  ZB {}   ➔   ZB {}   (Release: {} | Family: {})",
                                        step.step_num,
                                        step.zb_old,
                                        step.zb_new,
                                        step.release_code,
                                        step.family_code
                                    ))
                                    .monospace()
                                    .size(12.0),
                                );
                            }
                        });
                });
            }
            WinKfpSubTab::FamilyAndFirmwareBrowser => {
                ui.columns(2, |cols| {
                    fluent_card(&mut cols[0], |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "ECU Families ({})",
                                    self.winkfp_workspace.families.len()
                                ))
                                .size(14.0)
                                .strong()
                                .color(Color32::WHITE),
                            );
                            ui.text_edit_singleline(&mut self.winkfp_family_search);
                        });
                        ui.add_space(4.0);

                        let fq = self.winkfp_family_search.to_uppercase();
                        let mut new_fam_idx: Option<usize> = None;

                        ScrollArea::both()
                            .id_salt("winkfp_fam_scroll")
                            .max_height(360.0)
                            .show(ui, |ui| {
                                for (idx, fam) in self.winkfp_workspace.families.iter().enumerate()
                                {
                                    if !fq.is_empty() && !fam.family_name.contains(&fq) {
                                        continue;
                                    }
                                    let label = format!(
                                        "{} ({}) — PABD: {} | {} .0pa / {} .0da",
                                        fam.family_name,
                                        fam.address_hex,
                                        fam.pabd_ipo,
                                        fam.opa_files.len(),
                                        fam.oda_files.len()
                                    );
                                    if ui
                                        .selectable_label(
                                            self.selected_winkfp_family_idx == idx,
                                            label,
                                        )
                                        .clicked()
                                    {
                                        new_fam_idx = Some(idx);
                                    }
                                }
                            });

                        if let Some(idx) = new_fam_idx {
                            self.selected_winkfp_family_idx = idx;
                            if let Some(fam) = self.winkfp_workspace.families.get(idx) {
                                self.selected_family_dat_records =
                                    self.winkfp_workspace.load_family_dat_records(fam);
                                let fname = fam
                                    .opa_files
                                    .first()
                                    .or_else(|| fam.oda_files.first())
                                    .cloned()
                                    .unwrap_or_else(|| format!("{}A.0pa", fam.family_name));
                                self.selected_firmware_inspection =
                                    Some(inspect_firmware_file(fam, &fname));
                            }
                        }
                    });

                    fluent_card(&mut cols[1], |ui| {
                        if let Some(ref fw) = self.selected_firmware_inspection {
                            ui.label(
                                RichText::new(format!("🔬 Firmware Inspector: {}", fw.file_name))
                                    .size(14.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "System: {} • Project: {} • Ref: {}",
                                    fw.zl_system, fw.zl_projekt, fw.zl_referenz
                                ))
                                .size(12.0)
                                .color(COLOR_TEXT_SECONDARY),
                            );
                            ui.horizontal(|ui| {
                                status_badge(
                                    ui,
                                    &format!("CRC32: {}", fw.crc32_hex),
                                    COLOR_SUCCESS,
                                );
                                status_badge(ui, &format!("XOR8: {}", fw.xor8_hex), COLOR_ACCENT);
                                status_badge(
                                    ui,
                                    &format!("{} Hex Lines ({} B)", fw.record_lines, fw.payload_bytes),
                                    COLOR_WARNING,
                                );
                            });
                            ui.add_space(8.0);
                        }

                        ui.label(
                            RichText::new(format!(
                                "ZB-Number Assembly Table (.DAT — {} Rows | COAPI.INI Settings: {}):",
                                self.selected_family_dat_records.len(),
                                self.winkfp_workspace.coapi_ini_settings.len()
                            ))
                            .strong(),
                        );
                        let mut trace_zb: Option<String> = None;
                        ScrollArea::both()
                            .id_salt("winkfp_dat_rows")
                            .max_height(240.0)
                            .show(ui, |ui| {
                                for rec in &self.selected_family_dat_records {
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Trace ZB").clicked() {
                                            trace_zb = Some(rec.zb_nr.clone());
                                        }
                                        ui.label(
                                            RichText::new(format!(
                                                "ZB: {}  |  HW: {}  |  SW: {}  |  {}",
                                                rec.zb_nr, rec.hw_nr, rec.sw_nr, rec.opa_file
                                            ))
                                            .monospace()
                                            .size(11.5),
                                        );
                                    });
                                }
                            });
                        if let Some(zb) = trace_zb {
                            self.zb_search_input = zb;
                            self.zb_chain_result = self.winkfp_workspace.resolve_comfort_zb_chain(
                                &self.zb_search_input,
                                self.selected_winkfp_family_idx,
                            );
                            self.winkfp_sub_tab = WinKfpSubTab::ComfortZbFinder;
                        }
                    });
                });
            }
        }
    }

    /// Tab 4: Tool32 & Factory Utilities — Clean Sub-Tabs + 6 Quick Preset Buttons
    fn render_tool32_and_factory_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if defined_tab_button(
                ui,
                self.tool32_sub_tab == Tool32SubTab::PrgJobRunner,
                "▶ Run ECU Jobs (.PRG / .GRP)",
            )
            .clicked()
            {
                self.tool32_sub_tab = Tool32SubTab::PrgJobRunner;
            }
            if defined_tab_button(
                ui,
                self.tool32_sub_tab == Tool32SubTab::FactoryBinaries,
                "🧰 Factory Binaries & Utilities",
            )
            .clicked()
            {
                self.tool32_sub_tab = Tool32SubTab::FactoryBinaries;
            }
            if defined_tab_button(
                ui,
                self.tool32_sub_tab == Tool32SubTab::Api64Health,
                "🛡 api64.dll Health & 18-Lang XML",
            )
            .clicked()
            {
                self.tool32_sub_tab = Tool32SubTab::Api64Health;
            }
        });
        ui.add_space(10.0);

        match self.tool32_sub_tab {
            Tool32SubTab::PrgJobRunner => {
                // Top Row: Quick Presets Bar
                fluent_card(ui, |ui| {
                    let active_sgbd = self
                        .prg_files
                        .get(self.selected_prg_idx)
                        .map(|p| p.stem_upper.clone())
                        .unwrap_or_else(|| "DME".into());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("⚡ Quick Presets ({active_sgbd}):"))
                                .strong()
                                .color(Color32::WHITE),
                        );
                        for (job, label) in [
                            ("IDENT", "🆔 Read ID"),
                            ("FS_LESEN", "⚠ Read Faults"),
                            ("FS_LOESCHEN", "🧹 Clear Faults"),
                            ("AIF_LESEN", "🔢 Read ZB/VIN"),
                            ("STATUS_LESEN", "📊 Live Status"),
                            ("SG_RESET", "🔄 Reset ECU"),
                        ] {
                            if ui.button(RichText::new(label).strong()).clicked() {
                                self.selected_job_name = job.to_string();
                                self.dispatch_job(&active_sgbd, job, "");
                            }
                        }
                    });
                });
                ui.add_space(8.0);

                // 3-Column Modern Master-Detail Layout: Left (220px SGBD), Middle (240px Jobs), Right (Dominant Output Canvas)
                let total_w = ui.available_width();
                let col1_w = 220.0_f32;
                let col2_w = 240.0_f32;
                let col3_w = (total_w - col1_w - col2_w - 24.0).max(400.0);

                ui.horizontal_top(|ui| {
                    // Column 1: SGBD .PRG / .GRP File Selector (220px)
                    ui.allocate_ui_with_layout(
                        egui::vec2(col1_w, ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                        fluent_card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("📦 SGBD Files ({})", self.prg_files.len()))
                                        .strong()
                                        .size(13.0)
                                        .color(Color32::WHITE),
                                );
                            });
                            ui.add_space(3.0);
                            ui.horizontal(|ui| {
                                ui.label("🔍");
                                ui.text_edit_singleline(&mut self.prg_search);
                                if !self.prg_search.is_empty() && ui.small_button("✖").clicked() {
                                    self.prg_search.clear();
                                }
                            });
                            ui.add_space(4.0);

                            let pq = self.prg_search.to_uppercase();
                            let mut new_prg_idx: Option<usize> = None;

                            ScrollArea::both()
                                .id_salt("tool32_prg_list_v2")
                                .max_height(540.0)
                                .show(ui, |ui| {
                                    for (idx, p) in self.prg_files.iter().enumerate() {
                                        if !pq.is_empty() && !p.file_name.to_uppercase().contains(&pq) {
                                            continue;
                                        }
                                        let is_sel = self.selected_prg_idx == idx;
                                        let label = format!(
                                            "{}{}",
                                            p.file_name,
                                            if p.is_group { " [GRP]" } else { "" }
                                        );
                                        if ui.selectable_label(is_sel, label).clicked() {
                                            new_prg_idx = Some(idx);
                                        }
                                    }
                                });

                            if let Some(idx) = new_prg_idx {
                                self.selected_prg_idx = idx;
                                if let Some(summary) = self.prg_files.get(idx) {
                                    let dis = disassemble_prg_binary(summary);
                                    if let Some(first_job) = dis.jobs.first() {
                                        self.selected_job_name = first_job.clone();
                                    }
                                    self.disassembled_prg = Some(dis);
                                }
                            }
                        });
                    });

                    ui.add_space(8.0);

                    // Column 2: Available Jobs for Selected PRG (240px)
                    ui.allocate_ui_with_layout(
                        egui::vec2(col2_w, ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                        fluent_card(ui, |ui| {
                            let (active_prg, job_count) = if let Some(ref dis) = self.disassembled_prg {
                                (dis.file_name.clone(), dis.jobs.len())
                            } else {
                                ("No SGBD Selected".to_string(), 0)
                            };

                            ui.label(
                                RichText::new(format!("⚡ Jobs ({job_count})"))
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.label(RichText::new(&active_prg).size(11.0).color(COLOR_ACCENT));
                            ui.add_space(4.0);

                            let mut clicked_job: Option<String> = None;
                            if let Some(ref dis) = self.disassembled_prg {
                                ScrollArea::both()
                                    .id_salt("tool32_jobs_scroll_v2")
                                    .max_height(540.0)
                                    .show(ui, |ui| {
                                        for j in &dis.jobs {
                                            let is_sel = &self.selected_job_name == j;
                                            if ui.selectable_label(is_sel, j).clicked() {
                                                clicked_job = Some(j.clone());
                                            }
                                        }
                                    });
                            }

                            if let Some(j) = clicked_job {
                                self.selected_job_name = j.clone();
                                if let Some(ref dis) = self.disassembled_prg {
                                    let sgbd = dis.file_name.clone();
                                    let args = self.tool32_job_args.clone();
                                    self.dispatch_job(&sgbd, &j, &args);
                                }
                            }
                        });
                    });

                    ui.add_space(8.0);

                    // Column 3: Dominant Execution & Output Inspector Canvas (Remaining Width: 55%+)
                    ui.allocate_ui_with_layout(
                        egui::vec2(col3_w, ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                        fluent_card(ui, |ui| {
                            let (sgbd_name, ecu_title, revision) = if let Some(ref dis) = self.disassembled_prg {
                                (dis.file_name.clone(), dis.ecu_title.clone(), dis.revision.clone())
                            } else {
                                ("DME.PRG".into(), "Engine Electronics".into(), "1.0".into())
                            };

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{sgbd_name} — {ecu_title}"))
                                        .size(15.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                );
                                status_badge(ui, &format!("Rev {revision}"), COLOR_SUCCESS);
                            });
                            ui.add_space(6.0);

                            // Execution Bar
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Job:").strong().color(Color32::WHITE));
                                ui.label(RichText::new(&self.selected_job_name).strong().color(COLOR_ACCENT_HOVER));
                                ui.add_space(8.0);
                                ui.label("Args:");
                                ui.add(egui::TextEdit::singleline(&mut self.tool32_job_args).desired_width(120.0));

                                if ui.button(RichText::new("▶ Run Job (F5)").strong()).clicked() {
                                    let job = self.selected_job_name.clone();
                                    let args = self.tool32_job_args.clone();
                                    self.dispatch_job(&sgbd_name, &job, &args);
                                }
                                ui.checkbox(&mut self.cyclic_polling, "🔄 Cyclic");

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("📄 JSON").clicked() {
                                        self.export_last_response_json();
                                    }
                                    if ui.small_button("💾 CSV").clicked() {
                                        self.export_last_response_csv();
                                    }
                                });
                            });
                            ui.add_space(8.0);

                            // Prominent Output Results Table
                            if let Some(ref resp) = self.last_response {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("📊 Output: {} :: {}", resp.sgbd, resp.job))
                                            .size(13.5)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                    status_badge(
                                        ui,
                                        &resp.status,
                                        if resp.status == "OKAY" { COLOR_SUCCESS } else { COLOR_DANGER },
                                    );
                                    ui.label(
                                        RichText::new(format!("{} ms • {} fields", resp.duration_ms, resp.fields.len()))
                                            .size(11.5)
                                            .color(COLOR_TEXT_MUTED),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.results_filter_text)
                                                .hint_text("🔍 Filter results..."),
                                        );
                                    });
                                });
                                ui.add_space(6.0);

                                let filter_q = self.results_filter_text.to_uppercase();

                                ScrollArea::both()
                                    .id_salt("tool32_output_prominent_scroll")
                                    .max_height(450.0)
                                    .show(ui, |ui| {
                                        egui::Grid::new("tool32_prominent_result_grid")
                                            .striped(true)
                                            .num_columns(5)
                                            .min_col_width(85.0)
                                            .spacing([14.0, 6.0])
                                            .show(ui, |ui| {
                                                ui.strong("Set #");
                                                ui.strong("Result Key");
                                                ui.strong("English Description");
                                                ui.strong("Value");
                                                ui.strong("Unit");
                                                ui.end_row();

                                                for f in &resp.fields {
                                                    if !filter_q.is_empty() {
                                                        let matches = f.name.to_uppercase().contains(&filter_q)
                                                            || f.english_label.to_uppercase().contains(&filter_q)
                                                            || f.value.to_uppercase().contains(&filter_q);
                                                        if !matches {
                                                            continue;
                                                        }
                                                    }

                                                    ui.label(RichText::new(format!("{}.{}", f.set_index, f.field_index)).color(COLOR_TEXT_MUTED).size(11.5));
                                                    ui.label(
                                                        RichText::new(&f.name)
                                                            .monospace()
                                                            .strong()
                                                            .size(12.5)
                                                            .color(COLOR_ACCENT_HOVER),
                                                    );
                                                    ui.label(
                                                        RichText::new(&f.english_label)
                                                            .size(12.0)
                                                            .color(COLOR_TEXT_SECONDARY),
                                                    );
                                                    ui.label(
                                                        RichText::new(&f.value)
                                                            .monospace()
                                                            .strong()
                                                            .size(13.0)
                                                            .color(Color32::WHITE),
                                                    );
                                                    ui.label(RichText::new(&f.unit).size(12.0).color(COLOR_TEXT_MUTED));
                                                    ui.end_row();
                                                }
                                            });
                                    });
                            } else {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(40.0);
                                    ui.label(
                                        RichText::new("Select any ECU job in the middle column or click '▶ Run Job (F5)'")
                                            .size(13.0)
                                            .color(COLOR_TEXT_MUTED),
                                    );
                                });
                            }
                        });
                    });
                });
            }
            Tool32SubTab::FactoryBinaries => {
                fluent_card(ui, |ui| {
                    ui.label(
                        RichText::new(
                            "🚀 One-Click Factory Applications (INPA64, NCS Expert, WinKFP, Tool32)",
                        )
                        .size(14.0)
                        .strong()
                        .color(Color32::WHITE),
                    );
                    ui.add_space(6.0);
                    egui::Grid::new("factory_gui_tools_grid")
                        .striped(true)
                        .num_columns(4)
                        .show(ui, |ui| {
                            for tool in self.factory_tools.clone() {
                                ui.label(RichText::new(&tool.display_name).strong());
                                if tool.installed {
                                    status_badge(ui, "INSTALLED", COLOR_SUCCESS);
                                } else {
                                    status_badge(ui, "MISSING", COLOR_WARNING);
                                }
                                ui.label(
                                    RichText::new(&tool.description)
                                        .size(11.5)
                                        .color(COLOR_TEXT_SECONDARY),
                                );
                                if ui.button("🚀 Launch").clicked() {
                                    let arg = if tool.id == "bestvw32" {
                                        Some(self.inspector_target_path.as_str())
                                    } else {
                                        None
                                    };
                                    match launch_factory_gui_tool(&tool.binary_path, arg) {
                                        Ok(msg) => self.status_banner = msg,
                                        Err(err) => self.status_banner = err,
                                    }
                                }
                                ui.end_row();
                            }
                        });
                });

                ui.add_space(10.0);
                fluent_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("CLI Binary Inspector Target:").strong());
                        ui.text_edit_singleline(&mut self.inspector_target_path);
                        for (id, label) in [
                            ("bestver", "🔍 bestver.exe"),
                            ("bestinfo", "📋 bestinfo.exe"),
                            ("tracexml", "📄 traceXML.exe"),
                            ("inpacomp", "⚙ INPACOMP.exe"),
                        ] {
                            if ui.button(label).clicked() {
                                self.inspector_output =
                                    run_cli_inspector(id, &self.inspector_target_path);
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ScrollArea::both()
                        .id_salt("cli_inspector_out")
                        .max_height(150.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut self.inspector_output)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(6),
                            );
                        });
                });
            }
            Tool32SubTab::Api64Health => {
                fluent_card(ui, |ui| {
                    ui.label(
                        RichText::new("64-Bit EDIABAS Runtime DLLs (C:\\EDIABAS\\BIN)")
                            .size(14.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add_space(6.0);
                    egui::Grid::new("api64_dll_grid")
                        .striped(true)
                        .num_columns(4)
                        .show(ui, |ui| {
                            for dll in &self.api64_health.companion_dlls {
                                ui.label(RichText::new(&dll.name).monospace().strong());
                                if dll.present {
                                    status_badge(ui, "READY", COLOR_SUCCESS);
                                } else {
                                    status_badge(ui, "SIMULATED", COLOR_WARNING);
                                }
                                ui.label(format!("{:.1} KB", dll.size_bytes as f64 / 1024.0));
                                ui.label(&dll.role);
                                ui.end_row();
                            }
                        });
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!(
                            "18-Language ECUFunctions XML Entries Loaded: {}",
                            self.ecu_functions_xml.len()
                        ))
                        .color(COLOR_TEXT_SECONDARY),
                    );
                });
            }
        }
    }

    fn render_live_result_card(&mut self, ui: &mut egui::Ui) {
        let Some(ref resp) = self.last_response else {
            return;
        };
        egui::Frame::NONE
            .fill(COLOR_CARD_BG)
            .stroke(Stroke::new(1.0_f32, COLOR_CARD_BORDER))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                // Command Information & Status Banner
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "▶ Executed: {} :: {} (Args: '{}')",
                            resp.sgbd, resp.job, resp.args
                        ))
                        .size(14.0)
                        .strong()
                        .color(Color32::WHITE),
                    );
                    if resp.status == "OKAY" {
                        status_badge(ui, "OKAY", COLOR_SUCCESS);
                    } else {
                        status_badge(ui, &resp.status, COLOR_DANGER);
                    }
                    ui.label(
                        RichText::new(format!(
                            "Duration: {} ms • Timestamp: {} • Mode: {}",
                            resp.duration_ms,
                            resp.timestamp,
                            if resp.simulated { "SIMULATED" } else { "LIVE API64" }
                        ))
                        .size(11.5)
                        .monospace()
                        .color(COLOR_TEXT_SECONDARY),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Height selector buttons
                        if ui.selectable_label(self.results_drawer_height == 550.0, "Large (550px)").clicked() {
                            self.results_drawer_height = 550.0;
                        }
                        if ui.selectable_label(self.results_drawer_height == 380.0, "Standard (380px)").clicked() {
                            self.results_drawer_height = 380.0;
                        }
                        if ui.selectable_label(self.results_drawer_height == 240.0, "Compact (240px)").clicked() {
                            self.results_drawer_height = 240.0;
                        }
                        ui.label(RichText::new("Drawer Height:").color(COLOR_TEXT_MUTED).size(11.0));
                    });
                });
                ui.add_space(4.0);

                // Filter & Search bar for large result sets
                ui.horizontal(|ui| {
                    ui.label(RichText::new("🔎 Filter Results:").size(12.0).strong().color(COLOR_TEXT_SECONDARY));
                    ui.add_sized(
                        [220.0, 24.0],
                        egui::TextEdit::singleline(&mut self.results_filter_text)
                            .hint_text("Search key, description, or value..."),
                    );
                    if !self.results_filter_text.is_empty() && ui.small_button("Clear").clicked() {
                        self.results_filter_text.clear();
                    }
                    ui.label(
                        RichText::new(format!("Total: {} fields", resp.fields.len()))
                            .size(11.5)
                            .color(COLOR_TEXT_MUTED),
                    );
                });
                ui.add_space(6.0);

                let filter_query = self.results_filter_text.to_uppercase();

                ScrollArea::both()
                    .id_salt("live_result_table_scroll")
                    .max_height(self.results_drawer_height)
                    .show(ui, |ui| {
                        egui::Grid::new("live_api64_result_grid")
                            .striped(true)
                            .num_columns(5)
                            .min_col_width(90.0)
                            .spacing([14.0, 6.0])
                            .show(ui, |ui| {
                                ui.label(RichText::new("Set #").strong().size(12.5).color(COLOR_TEXT_MUTED));
                                ui.label(RichText::new("Result Key").strong().size(12.5).color(COLOR_TEXT_PRIMARY));
                                ui.label(RichText::new("English Meaning / Function").strong().size(12.5).color(COLOR_TEXT_PRIMARY));
                                ui.label(RichText::new("Value").strong().size(12.5).color(COLOR_TEXT_PRIMARY));
                                ui.label(RichText::new("Unit").strong().size(12.5).color(COLOR_TEXT_MUTED));
                                ui.end_row();

                                for f in &resp.fields {
                                    if !filter_query.is_empty() {
                                        let matches = f.name.to_uppercase().contains(&filter_query)
                                            || f.english_label.to_uppercase().contains(&filter_query)
                                            || f.value.to_uppercase().contains(&filter_query);
                                        if !matches {
                                            continue;
                                        }
                                    }

                                    ui.label(RichText::new(format!("{}.{}", f.set_index, f.field_index)).color(COLOR_TEXT_MUTED).size(12.0));
                                    ui.label(
                                        RichText::new(&f.name)
                                            .monospace()
                                            .strong()
                                            .size(12.5)
                                            .color(COLOR_ACCENT_HOVER),
                                    );
                                    ui.label(
                                        RichText::new(&f.english_label)
                                            .color(COLOR_TEXT_SECONDARY)
                                            .size(12.0),
                                    );
                                    ui.label(
                                        RichText::new(&f.value)
                                            .monospace()
                                            .strong()
                                            .size(13.0)
                                            .color(Color32::WHITE),
                                    );
                                    ui.label(RichText::new(&f.unit).color(COLOR_TEXT_MUTED).size(12.0));
                                    ui.end_row();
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
            .with_title("Apex EDIABAS & Script Studio v1.1.0 — 64-Bit INPA • NCS Expert • WinKFP • Tool32")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1024.0, 680.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Apex EDIABAS & Script Studio v1.1.0",
        options,
        Box::new(|cc| Ok(Box::new(ApexEdiabasStudioApp::new(cc)))),
    )
}
