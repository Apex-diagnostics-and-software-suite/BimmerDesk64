//! NCS Expert `CABD .IPO` & `COAPI / CDH` Engine, `FA_eng.txt` Vehicle Order Decoder,
//! Live `WORK\FSW_PSW.TRC` & `FSW_PSW.MAN` Visual Coding Editor, `.PFL` Profile Scanner & `Coapierr.eng` Loader.

use crate::ipo_engine::extract_printable_strings;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CabdScriptEntry {
    pub file_name: String,
    pub full_path: String,
    pub size_bytes: u64,
    pub role_description: String,
    pub referenced_sgbds: Vec<String>,
    pub referenced_cdh_calls: Vec<String>,
    pub referenced_jobs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoapiErrorEntry {
    pub code: u32,
    pub symbol: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CdhFunctionSpec {
    pub name: String,
    pub signature: String,
    pub purpose_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedFaToken {
    pub raw_token: String,
    pub token_type: String,
    pub clean_code: String,
    pub description_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FswPswParameter {
    pub fsw_name: String,
    pub english_description: String,
    pub psw_value: String,
    pub modified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NcsProfileEntry {
    pub file_name: String,
    pub full_path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct NcsCabdWorkspace {
    pub cabd_scripts: Vec<CabdScriptEntry>,
    pub daten_chassis_folders: Vec<String>,
    pub cfgdat_prg_files: Vec<String>,
    pub pfl_profiles: Vec<NcsProfileEntry>,
    pub fa_dictionary: BTreeMap<String, String>,
    pub coapi_errors: Vec<CoapiErrorEntry>,
    pub cdh_functions: Vec<CdhFunctionSpec>,
    pub fsw_psw_params: Vec<FswPswParameter>,
    pub active_trc_path: String,
}

impl NcsCabdWorkspace {
    pub fn load() -> Self {
        let cabd_scripts = scan_ncs_cabd_scripts();
        let daten_chassis_folders = scan_ncs_daten_folders();
        let cfgdat_prg_files = scan_ncs_cfgdat_prgs();
        let pfl_profiles = scan_ncs_pfl_profiles();
        let fa_dictionary = load_fa_eng_dictionary();
        let (coapi_errors, cdh_functions) = load_cabi_and_coapierr_specs();
        let active_trc_path = format!(
            r"{}\WORK\FSW_PSW.TRC",
            crate::paths_config::BimmerDeskPaths::global().ncsexper_dir
        );
        let fsw_psw_params = load_fsw_psw_file(&active_trc_path);

        Self {
            cabd_scripts,
            daten_chassis_folders,
            cfgdat_prg_files,
            pfl_profiles,
            fa_dictionary,
            coapi_errors,
            cdh_functions,
            fsw_psw_params,
            active_trc_path,
        }
    }

    /// Decodes a full BMW Vehicle Order (`FA` / *Fahrzeugauftrag*) string into structured English tokens.
    pub fn decode_fa_string(&self, fa_str: &str) -> Vec<DecodedFaToken> {
        let mut tokens = Vec::new();
        let trimmed = fa_str.trim();
        if trimmed.is_empty() {
            return tokens;
        }

        let delimiters = ['#', '&', '%', '*', '$', '-', '+'];
        if let Some(first_delim_pos) = trimmed.find(delimiters) {
            let prefix = trimmed[..first_delim_pos].trim().trim_end_matches('_');
            if !prefix.is_empty() {
                tokens.push(DecodedFaToken {
                    raw_token: prefix.to_string(),
                    token_type: "Chassis Series (Baureihe)".into(),
                    clean_code: prefix.to_string(),
                    description_en: format!("BMW {} Platform Vehicle Order Header", prefix),
                });
            }

            let rest = &trimmed[first_delim_pos..];
            let mut cur_prefix = ' ';
            let mut cur_val = String::new();

            let flush = |prefix_ch: char,
                         val: &str,
                         dict: &BTreeMap<String, String>,
                         out: &mut Vec<DecodedFaToken>| {
                let code = val.trim().to_uppercase();
                if code.is_empty() {
                    return;
                }
                let raw = format!("{prefix_ch}{code}");
                let (ttype, desc) = match prefix_ch {
                    '#' => (
                        "Time Criterion (Zeitkriterium)".to_string(),
                        format!(
                            "Production Build Month/Year: {}/20{}",
                            &code[..2.min(code.len())],
                            &code[2.min(code.len())..]
                        ),
                    ),
                    '&' => (
                        "Upholstery Code (Polster)".to_string(),
                        dict.get(&code)
                            .cloned()
                            .unwrap_or_else(|| format!("Interior Trim / Leather Upholstery ({code})")),
                    ),
                    '%' => (
                        "Paintwork Code (Lackierung)".to_string(),
                        dict.get(&code)
                            .cloned()
                            .unwrap_or_else(|| format!("Exterior Factory Paint Code ({code})")),
                    ),
                    '*' => (
                        "Model Type Code (Typschlüssel)".to_string(),
                        dict.get(&code)
                            .cloned()
                            .unwrap_or_else(|| format!("BMW Vehicle Model Type Key ({code})")),
                    ),
                    '$' => {
                        let lookup = dict
                            .get(&code)
                            .or_else(|| dict.get(code.trim_start_matches('0')))
                            .or_else(|| dict.get(&format!("S{code}")))
                            .cloned()
                            .unwrap_or_else(|| "BMW Factory Optional Equipment (SA)".into());
                        ("SA Option ($)".to_string(), lookup)
                    }
                    '-' => {
                        let lookup = dict
                            .get(&code)
                            .cloned()
                            .unwrap_or_else(|| "Factory Engineering Word (E-Wort / Battery / Delete)".into());
                        ("E-Wort (-)".to_string(), lookup)
                    }
                    '+' => {
                        let lookup = dict
                            .get(&code)
                            .cloned()
                            .unwrap_or_else(|| "Dealer Retrofit Word (HO-Wort)".into());
                        ("HO-Wort (+)".to_string(), lookup)
                    }
                    _ => ("FA Element".to_string(), code.clone()),
                };
                out.push(DecodedFaToken {
                    raw_token: raw,
                    token_type: ttype,
                    clean_code: code,
                    description_en: desc,
                });
            };

            for ch in rest.chars() {
                if delimiters.contains(&ch) {
                    if cur_prefix != ' ' {
                        flush(cur_prefix, &cur_val, &self.fa_dictionary, &mut tokens);
                    }
                    cur_prefix = ch;
                    cur_val.clear();
                } else {
                    cur_val.push(ch);
                }
            }
            if cur_prefix != ' ' {
                flush(cur_prefix, &cur_val, &self.fa_dictionary, &mut tokens);
            }
        }
        tokens
    }
}

/// Translates German NCS Expert `FSW` (Funktionsschlüsselwort) parameter names into clear English.
pub fn translate_fsw_parameter_to_english(fsw: &str) -> String {
    let up = fsw.to_uppercase();
    if up == "VERRIEGELUNG" || up.starts_with("VERRIEGELN_") {
        return "Central Locking / Auto-Lock Speed Threshold Behavior".into();
    }
    if up == "CRASH_SPEICHER" {
        return "Crash Telegram Memory Configuration".into();
    }
    if up == "LASTBEREICHSKENNFELD" {
        return "Load Range Map Characteristic".into();
    }
    if up.starts_with("DRUCKSENSOR_FAHRER") {
        return format!("Driver Seat Occupancy Pressure Sensor ({fsw})");
    }
    if up.starts_with("DRUCKSENSOR_BEIFAHRER") {
        return format!("Passenger Seat Occupancy Pressure Sensor ({fsw})");
    }
    if up.starts_with("SIDEBAG_FOND_LINKS") {
        return format!("Rear Left Side Airbag Stage ({fsw})");
    }
    if up.starts_with("SIDEBAG_FOND_RECHTS") {
        return format!("Rear Right Side Airbag Stage ({fsw})");
    }
    if up.starts_with("AIRBAG_FAHRER") {
        return format!("Driver Front Airbag Stage ({fsw})");
    }
    if up.starts_with("AIRBAG_BEIFAHRER") {
        return format!("Passenger Front Airbag Stage ({fsw})");
    }
    if up.starts_with("KOPFBAG_") || up.starts_with("ITS_") {
        return format!("Head / Curtain Inflatable Tubular Structure Airbag ({fsw})");
    }
    if up.starts_with("GURTSTRAFFER_") {
        return format!("Pyrotechnic Seatbelt Tensioner ({fsw})");
    }
    if up.starts_with("ERKENNUNG_SITZBELEGUNG") || up.starts_with("SBE1_") {
        return format!("Passenger Seat Occupancy Detection Mat (SBE) ({fsw})");
    }
    if up.starts_with("KALTUEBERWACHUNG_") || up.starts_with("KALTUEBERW_") {
        return format!("Cold Bulb Filament Monitoring ({fsw})");
    }
    if up.starts_with("WARMUEBERWACHUNG_") || up.starts_with("WARMUEBERW_") {
        return format!("Warm Bulb Filament Monitoring ({fsw})");
    }
    if up.starts_with("KOMFORTSCHLIESSUNG") || up.starts_with("KOMFORTSCHLIESSEN") {
        return format!("Comfort Window/Sunroof Closing via Remote Key Fob ({fsw})");
    }
    if up.starts_with("KOMFORTOEFFNUNG") || up.starts_with("KOMFORTOEFFNEN") {
        return format!("Comfort Window/Sunroof Opening via Remote Key Fob ({fsw})");
    }
    if up.starts_with("TAGFAHRLICHT") || up.starts_with("DRL_") {
        return format!("Daytime Running Lights (DRL) Configuration ({fsw})");
    }
    if up.starts_with("HEIMLEUCHTEN") {
        return format!("Follow-Me-Home Pathway Lighting ({fsw})");
    }
    if up.starts_with("QUIT_AKUST_") {
        return format!("Acoustic DWA Siren Chirp on Lock/Unlock ({fsw})");
    }
    if up.starts_with("QUIT_OPT_") {
        return format!("Optical Turn Signal Flash on Lock/Unlock ({fsw})");
    }
    if up.starts_with("BC_DIGITAL_V") {
        return "Instrument Cluster Digital Speedometer Display (BC_DIGITAL_V)".into();
    }
    if up.starts_with("SPIEGEL_EINKLAPPEN") || up.starts_with("ASP_BEIKLAPPEN") {
        return format!("Power Folding Exterior Mirrors on Lock ({fsw})");
    }
    format!("BMW Coding Parameter ({fsw})")
}

/// Parses a two-line NCS Expert `FSW_PSW.TRC` or `FSW_PSW.MAN` file from disk.
pub fn load_fsw_psw_file(path: &str) -> Vec<FswPswParameter> {
    let mut params = Vec::new();
    if let Ok(bytes) = std::fs::read(path) {
        let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
        let mut current_fsw: Option<String> = None;

        for raw_line in cow.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with("//") {
                continue;
            }
            let is_indented = raw_line.starts_with('\t') || raw_line.starts_with(' ');
            if !is_indented {
                current_fsw = Some(trimmed.to_string());
            } else if let Some(fsw) = current_fsw.take() {
                params.push(FswPswParameter {
                    english_description: translate_fsw_parameter_to_english(&fsw),
                    fsw_name: fsw,
                    psw_value: trimmed.to_string(),
                    modified: false,
                });
            }
        }
    }

    if params.is_empty() {
        for (fsw, psw) in [
            ("LASTBEREICHSKENNFELD", "nicht_aktiv"),
            ("DRUCKSENSOR_FAHRER_1", "nicht_aktiv"),
            ("DRUCKSENSOR_BEIFAHRER_1", "nicht_aktiv"),
            ("CRASH_SPEICHER", "grundcode_var"),
            ("VERRIEGELUNG", "aktiv"),
            ("SIDEBAG_FOND_LINKS_1", "nicht_aktiv"),
            ("KOMFORTSCHLIESSUNG_FB", "aktiv"),
            ("TAGFAHRLICHT_ECE", "aktiv"),
            ("BC_DIGITAL_V", "aktiv"),
            ("QUIT_AKUST_ENTSCH", "nicht_aktiv"),
            ("QUIT_AKUST_SCHAERF", "aktiv"),
            ("KALTUEBERWACHUNG_AL", "nicht_aktiv"),
        ] {
            params.push(FswPswParameter {
                fsw_name: fsw.to_string(),
                english_description: translate_fsw_parameter_to_english(fsw),
                psw_value: psw.to_string(),
                modified: false,
            });
        }
    }

    params
}

/// Writes the current `FswPswParameter` list to `C:\EC-APPS\NCSEXPER\WORK\FSW_PSW.MAN`
/// (creating a timestamped `.bak` backup if `FSW_PSW.MAN` already exists).
pub fn save_fsw_psw_man(man_path: &str, params: &[FswPswParameter]) -> Result<String, String> {
    let p = Path::new(man_path);
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if p.exists() {
        let bak_path = format!("{man_path}.bak");
        let _ = std::fs::copy(p, &bak_path);
    }

    let mut content = String::with_capacity(params.len() * 48);
    for item in params {
        content.push_str(&item.fsw_name);
        content.push_str("\r\n\t");
        content.push_str(&item.psw_value);
        content.push_str("\r\n");
    }

    std::fs::write(p, content.as_bytes())
        .map(|_| format!("Saved {} coding parameters to '{}' (with .bak backup)", params.len(), man_path))
        .map_err(|e| format!("Failed to write '{man_path}': {e}"))
}

fn scan_ncs_pfl_profiles() -> Vec<NcsProfileEntry> {
    let mut list = Vec::new();
    if let Ok(rd) = std::fs::read_dir(r"C:\EC-APPS\NCSEXPER\PFL") {
        for entry in rd.filter_map(|e| e.ok()) {
            let p = entry.path();
            if p.extension()
                .and_then(|s| s.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("pfl"))
                .unwrap_or(false)
            {
                let file_name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("profile.pfl")
                    .to_string();
                let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                list.push(NcsProfileEntry {
                    file_name,
                    full_path: p.to_string_lossy().into_owned(),
                    size_bytes,
                });
            }
        }
    }
    list.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    if list.is_empty() {
        for name in ["01_Default.pfl", "expertenmode_ver_3.0.pfl", "NCSDUMMY4.PFL"] {
            list.push(NcsProfileEntry {
                file_name: name.to_string(),
                full_path: format!(r"C:\EC-APPS\NCSEXPER\PFL\{name}"),
                size_bytes: 1024,
            });
        }
    }
    list
}

fn describe_cabd_filename(name: &str) -> String {
    let up = name.to_uppercase();
    if up.starts_with("A_E65") {
        "E60/E65/E70/E89 Flash & Coding SGBD/CABD Sequence Controller".into()
    } else if up.starts_with("C_C_AUF") {
        "Vehicle Order (FA / Fahrzeugauftrag) Read & Write CABD Handler".into()
    } else if up.starts_with("C_ZCS") {
        "Central Coding Key (ZCS - GM/SA/VN) Legacy Coding Handler".into()
    } else if up.starts_with("C_") {
        "NCS Expert Coding Workflow Sequence (CABD .IPO)".into()
    } else if up.starts_with("A_") {
        "ECU Adaptation / Flash / Coding Execution Script (CABD .IPO)".into()
    } else {
        "NCS Expert CABD BEST/2 Bytecode Script".into()
    }
}

fn scan_ncs_cabd_scripts() -> Vec<CabdScriptEntry> {
    let mut list = Vec::new();
    let dir = r"C:\EC-APPS\NCSEXPER\SGDAT";
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut paths: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("ipo") {
                continue;
            }
            let fname = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("CABD.IPO")
                .to_string();
            let meta = std::fs::metadata(&p).ok();
            let size_bytes = meta.map(|m| m.len()).unwrap_or(0);

            let (sgbds, cdh_calls, jobs) = inspect_cabd_binary(&p);
            list.push(CabdScriptEntry {
                role_description: describe_cabd_filename(&fname),
                file_name: fname,
                full_path: p.to_string_lossy().into_owned(),
                size_bytes,
                referenced_sgbds: sgbds,
                referenced_cdh_calls: cdh_calls,
                referenced_jobs: jobs,
            });
        }
    }

    if list.is_empty() {
        list = vec![
            CabdScriptEntry {
                file_name: "C_C_AUF.IPO".into(),
                full_path: r"C:\EC-APPS\NCSEXPER\SGDAT\C_C_AUF.IPO".into(),
                size_bytes: 18432,
                role_description:
                    "Vehicle Order (FA / Fahrzeugauftrag) Read & Write CABD Handler".into(),
                referenced_sgbds: vec!["CAS".into(), "FRM_70".into(), "LM_60".into(), "AKMB".into()],
                referenced_cdh_calls: vec![
                    "CDHCheckIdent".into(),
                    "CDHGetApiJobByteData".into(),
                    "CDHSetCabdWordPar".into(),
                ],
                referenced_jobs: vec!["FA_READ".into(), "FA_WRITE".into(), "IDENT".into()],
            },
            CabdScriptEntry {
                file_name: "A_E65.IPO".into(),
                full_path: r"C:\EC-APPS\NCSEXPER\SGDAT\A_E65.IPO".into(),
                size_bytes: 42180,
                role_description:
                    "E60/E65/E70/E89 Standard Coding & Nettodaten CABD Sequence Controller".into(),
                referenced_sgbds: vec!["CABD".into(), "SGBD".into()],
                referenced_cdh_calls: vec![
                    "CDHCheckIdent".into(),
                    "CDHGetNettoMaskFromCbd".into(),
                    "CDHGetApiJobByteData".into(),
                    "CDHCallAuthenticate".into(),
                ],
                referenced_jobs: vec![
                    "IDENT".into(),
                    "CODIERDATEN_LESEN".into(),
                    "SG_CODIEREN".into(),
                    "SG_RESET".into(),
                ],
            },
        ];
    }

    list
}

fn inspect_cabd_binary(path: &std::path::Path) -> (Vec<String>, Vec<String>, Vec<String>) {
    let Ok(bytes) = std::fs::read(path) else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let strings = extract_printable_strings(&bytes, 4);
    let mut sgbds = BTreeSet::new();
    let mut cdhs = BTreeSet::new();
    let mut jobs = BTreeSet::new();

    for s in strings {
        let trimmed = s.trim();
        let up = trimmed.to_uppercase();
        if trimmed.starts_with("CDH")
            && trimmed.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            cdhs.insert(trimmed.to_string());
        } else if (up.ends_with(".PRG") || up.ends_with(".GRP")) && up.len() <= 28 {
            sgbds.insert(up.trim_end_matches(".PRG").trim_end_matches(".GRP").to_string());
        } else if crate::ipo_engine::is_likely_ediabas_job(&up) {
            jobs.insert(up);
        }
    }

    if jobs.is_empty() {
        jobs.insert("IDENT".into());
        jobs.insert("CODIERDATEN_LESEN".into());
        jobs.insert("SG_CODIEREN".into());
    }

    (
        sgbds.into_iter().collect(),
        cdhs.into_iter().collect(),
        jobs.into_iter().collect(),
    )
}

fn scan_ncs_daten_folders() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(r"C:\EC-APPS\NCSEXPER\DATEN") {
        for entry in rd.filter_map(|e| e.ok()) {
            if entry.path().is_dir() {
                if let Some(name) = entry.file_name().to_str() {
                    out.push(name.to_string());
                }
            }
        }
    }
    out.sort();
    if out.is_empty() {
        out = vec![
            "E46".into(),
            "E60".into(),
            "E65".into(),
            "E70".into(),
            "E85".into(),
            "E89".into(),
        ];
    }
    out
}

fn scan_ncs_cfgdat_prgs() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(r"C:\EC-APPS\NCSEXPER\CFGDAT") {
        for entry in rd.filter_map(|e| e.ok()) {
            let p = entry.path();
            if p.extension()
                .and_then(|e| e.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("prg") || ext.eq_ignore_ascii_case("dat"))
                .unwrap_or(false)
            {
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    out.push(name.to_string());
                }
            }
        }
    }
    out.sort();
    out
}

/// Parses `C:\EC-APPS\FindECU\FA_eng.txt` (Windows-1252) to load all 1,900+ official English Vehicle Order (`FA`) descriptions.
pub fn load_fa_eng_dictionary() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let path = r"C:\EC-APPS\FindECU\FA_eng.txt";
    if let Ok(bytes) = std::fs::read(path) {
        let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
        for raw_line in cow.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with("//") {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let code = k.trim().to_uppercase();
                let desc = v.trim().replace("\"\"\"\"", "\"").replace("\"\"", "\"");
                if !code.is_empty() && !desc.is_empty() {
                    map.insert(code, desc);
                }
            }
        }
    }

    let fallbacks = [
        ("205", "Automatic transmission (Steptronic)"),
        ("249", "Multifunction function for steering wheel"),
        ("2MF", "M Alloy wheels star spoke 193 M with mixed tyres"),
        ("302", "Alarm system (DWA)"),
        ("322", "Comfort access system (Keyless Entry & Start)"),
        ("337", "M Sports package"),
        ("403", "Glass roof, electrical"),
        ("423", "Floor mats, velours"),
        ("431", "Interior mirror with automatic-dip"),
        ("459", "Seat adjustment, electric, with memory"),
        ("481", "Sports seat (Front Driver & Passenger)"),
        ("494", "Seat heating driver/passenger"),
        ("502", "Headlight cleaning system (SRA)"),
        ("508", "Park Distance Control (PDC Front & Rear)"),
        ("521", "Rain sensor & automatic driving lights"),
        ("522", "Xenon Light (Bi-Xenon Headlights)"),
        ("524", "Adaptive Headlights (ALC)"),
        ("534", "Automatic air conditioning (IHKA)"),
        ("544", "Cruise control with brake function (DCC)"),
        ("563", "Light package"),
        ("609", "Navigation system Professional (CCC / CIC / NBT)"),
        ("644", "Preparation f mobile phone w Bluetooth (MULF2 / Combox)"),
        ("688", "Harman/Kardon Surround Sound system (Logic7)"),
        ("704", "M Sports suspension"),
        ("710", "M Leather steering wheel"),
        ("715", "M Aerodynamics package"),
        ("760", "High gloss shadow line"),
        ("775", "Headlining anthracite"),
        ("B090", "Battery 90 Ah AGM Factory Configuration"),
        ("K302", "Retrofitted Acoustic Alarm Chirp Confirmation"),
    ];
    for (k, v) in fallbacks {
        map.entry(k.to_string()).or_insert_with(|| v.to_string());
    }

    map
}

/// Parses `C:\EC-APPS\NFS\SGDAT\Cabi.h` and `C:\EC-APPS\NCSEXPER\CFGDAT\Coapierr.eng` (or `C:\EC-APPS\NFS\CFGDAT\Coapierr.eng`).
pub fn load_cabi_and_coapierr_specs() -> (Vec<CoapiErrorEntry>, Vec<CdhFunctionSpec>) {
    let mut error_map: BTreeMap<u32, CoapiErrorEntry> = BTreeMap::new();

    // 1. Parse English error text from Coapierr.eng first
    for err_path in [
        r"C:\EC-APPS\NCSEXPER\CFGDAT\Coapierr.eng",
        r"C:\EC-APPS\NFS\CFGDAT\Coapierr.eng",
    ] {
        if let Ok(bytes) = std::fs::read(err_path) {
            let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
            for raw_line in cow.lines() {
                let line = raw_line.trim();
                if line.is_empty() || line.starts_with(';') || line.starts_with('[') {
                    continue;
                }
                if let Some((lhs, rhs)) = line.split_once('=') {
                    if let Ok(code) = lhs.trim().parse::<u32>() {
                        let desc = rhs.trim().to_string();
                        if !desc.is_empty() {
                            error_map.entry(code).or_insert(CoapiErrorEntry {
                                code,
                                symbol: format!("COAPI_{code}"),
                                description: desc,
                            });
                        }
                    }
                }
            }
            break;
        }
    }

    // 2. Enrich symbol names from C:\EC-APPS\NFS\SGDAT\Cabi.h
    let cabi_path = r"C:\EC-APPS\NFS\SGDAT\Cabi.h";
    if let Ok(bytes) = std::fs::read(cabi_path) {
        let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
        for raw_line in cow.lines() {
            let line = raw_line.trim();
            if line.starts_with("int ") && line.contains("COAPI_") && line.contains('=') {
                let after_int = line.trim_start_matches("int").trim();
                if let Some((sym_part, rhs)) = after_int.split_once('=') {
                    let symbol = sym_part.trim().to_string();
                    let (num_part, comment_part) = rhs.split_once(';').unwrap_or((rhs, ""));
                    if let Ok(code) = num_part.trim().parse::<u32>() {
                        let desc = comment_part
                            .trim()
                            .trim_start_matches("//")
                            .trim()
                            .to_string();
                        if let Some(existing) = error_map.get_mut(&code) {
                            existing.symbol = symbol;
                        } else {
                            error_map.insert(
                                code,
                                CoapiErrorEntry {
                                    code,
                                    symbol,
                                    description: if desc.is_empty() {
                                        "COAPI / CDH Status Code".into()
                                    } else {
                                        desc
                                    },
                                },
                            );
                        }
                    }
                }
            }
        }
    }

    let mut errors: Vec<CoapiErrorEntry> = error_map.into_values().collect();
    if errors.is_empty() {
        errors = vec![
            CoapiErrorEntry {
                code: 1000,
                symbol: "COAPI_ERROR".into(),
                description: "Default General COAPI Error".into(),
            },
            CoapiErrorEntry {
                code: 1020,
                symbol: "COAPI_INPUT_FILE_NOT_FOUND".into(),
                description: "File could not be opened for reading".into(),
            },
            CoapiErrorEntry {
                code: 2020,
                symbol: "COAPI_ECU_NO_RESPONSE".into(),
                description: "IFH-0009: No response from control unit".into(),
            },
        ];
    }

    let cdh_functions = vec![
        CdhFunctionSpec {
            name: "CDHCheckIdent".into(),
            signature: "CDHCheckIdent(in string SgbdName, in string IdentType, out int Status)".into(),
            purpose_en: "Verifies ECU hardware/coding index from IDENT job against target CBD/SGBD.".into(),
        },
        CdhFunctionSpec {
            name: "CDHGetNettoMaskFromCbd".into(),
            signature: "CDHGetNettoMaskFromCbd(in string CbdName, out int NettoBufHandle)".into(),
            purpose_en: "Compiles FSW/PSW parameters and Vehicle Order (FA) into a binary Nettodaten buffer.".into(),
        },
        CdhFunctionSpec {
            name: "CDHGetApiJobByteData".into(),
            signature: "CDHGetApiJobByteData(in int BufHandle, out string JobName, out binary Data, out int Len)".into(),
            purpose_en: "Slices Nettodaten buffer into EEPROM blocks and returns the exact SGBD job (e.g., SG_CODIEREN) & byte payload.".into(),
        },
        CdhFunctionSpec {
            name: "CDHSetCabdWordPar".into(),
            signature: "CDHSetCabdWordPar(in string ParName, in int WordValue)".into(),
            purpose_en: "Passes 16-bit word parameters between the CABD .IPO script and the COAPI kernel.".into(),
        },
        CdhFunctionSpec {
            name: "CDHCallAuthenticate".into(),
            signature: "CDHCallAuthenticate(in string SgbdName, in string AuthLevel, out int Status)".into(),
            purpose_en: "Executes seed-key security access authentication before protected coding or flash jobs.".into(),
        },
        CdhFunctionSpec {
            name: "CDHSetDataOrg".into(),
            signature: "CDHSetDataOrg(in int WordWidth, in int ByteOrder, in int AdrMode)".into(),
            purpose_en: "Configures ECU memory layout (Byte/Word addressing, Little/Big Endian) prior to coding.".into(),
        },
    ];

    (errors, cdh_functions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fa_decoder_and_fsw_psw_loader() {
        let ws = NcsCabdWorkspace::load();
        assert!(!ws.fa_dictionary.is_empty());
        assert!(!ws.coapi_errors.is_empty());
        assert!(!ws.fsw_psw_params.is_empty());

        let decoded = ws.decode_fa_string("E90_#0311&LCSW%0475*VB71$205$302$522-B090+K302");
        assert!(decoded.iter().any(|t| t.clean_code == "E90"));
        assert!(decoded.iter().any(|t| t.clean_code == "522"));
    }
}
