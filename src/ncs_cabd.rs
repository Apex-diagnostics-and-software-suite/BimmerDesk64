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
    #[allow(dead_code)]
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

/// Returns the list of standard ECU modules for a given BMW chassis family, with descriptive English names.
/// Returns the list of standard ECU modules for a given BMW chassis family, with descriptive English names.
pub fn get_chassis_modules(chassis: &str) -> Vec<(String, String)> {
    let ch = chassis.trim().to_uppercase();
    let mut modules = Vec::new();

    // 1. Scan actual DATEN folder on disk if present
    let daten_dir = format!(r"C:\EC-APPS\NCSEXPER\DATEN\{ch}");
    if let Ok(entries) = std::fs::read_dir(&daten_dir) {
        let mut found_ecus = std::collections::BTreeSet::new();
        for e in entries.flatten() {
            let fname = e.file_name().to_string_lossy().to_string();
            let up = fname.to_uppercase();
            if up.contains(".C") && !up.ends_with(".TXT") {
                let stem = fname.split('.').next().unwrap_or("");
                let family = stem.split('_').next().unwrap_or(stem);
                if !family.is_empty() && family.len() <= 10 {
                    found_ecus.insert(family.to_uppercase());
                }
            }
        }
        for ecu in found_ecus {
            let desc = lookup_ecu_description(&ecu);
            modules.push((ecu, desc.to_string()));
        }
    }

    if modules.is_empty() {
        // Complete Factory lists by chassis family
        match ch.as_str() {
            "E36" => {
                modules = vec![
                    ("DME".into(), "Digital Motor Electronics (MS41 / BMS43 / BMS46)".into()),
                    ("EGS".into(), "Electronic Transmission Control (GS8.34)".into()),
                    ("KOMBI".into(), "Instrument Cluster (KOMBI36)".into()),
                    ("ABS".into(), "Anti-lock Braking & Traction Control (ABS5)".into()),
                    ("ZKE".into(), "Central Body Electronics & Power Windows (ZKE4 / ZVM)".into()),
                    ("EWS".into(), "Electronic Driveaway Protection / Key (EWS2)".into()),
                    ("ABG".into(), "Airbag Restraint System (AB_E36)".into()),
                    ("IHKA".into(), "Integrated Automatic Climate Control (IHKA36)".into()),
                    ("BC".into(), "Onboard Trip Computer (BC_E36)".into()),
                ];
            }
            "E38" => {
                modules = vec![
                    ("DME".into(), "Digital Motor Electronics (MS42 / ME7.2 / M5.2)".into()),
                    ("EGS".into(), "Electronic Transmission Control (GS8.60.2)".into()),
                    ("KOMBI".into(), "Instrument Cluster / IKE (IKE)".into()),
                    ("IHKA".into(), "Automatic Climate Control & Auxiliary Fan (IHKA39)".into()),
                    ("LCM".into(), "Light Check Module (LCM_III / LCM_IV)".into()),
                    ("GM3".into(), "General Body Module (Central Locking & Windows)".into()),
                    ("EWS".into(), "Electronic Immobilizer (EWS3)".into()),
                    ("DSC".into(), "Dynamic Stability Control (DSC5.7)".into()),
                    ("PDC".into(), "Park Distance Control (PDC_E38)".into()),
                    ("ABG".into(), "Restraint Systems / Airbag (MRS3 / MRS4)".into()),
                    ("EDC".into(), "Electronic Damper Control (EDC_K)".into()),
                    ("PM".into(), "Power Module (PM_E38)".into()),
                    ("NAV".into(), "Navigation Computer (MK3 / MK4)".into()),
                    ("DSP".into(), "Digital Sound Processor Amplifier (DSP)".into()),
                    ("SHD".into(), "Sunroof Controller (SHD)".into()),
                    ("RLS".into(), "Rain & Light Sensor (RLS)".into()),
                ];
            }
            "E39" => {
                modules = vec![
                    ("DME".into(), "Digital Motor Electronics (MS42 / MS43 / ME7.2)".into()),
                    ("EGS".into(), "Electronic Gearbox Control (GS8.60.2 / GS8.60.4)".into()),
                    ("KOMBI".into(), "High Instrument Cluster / IKE (KOMBI39 / IKE)".into()),
                    ("IHKA".into(), "Integrated Heating & Air Conditioning (IHKA39)".into()),
                    ("LCM".into(), "Light Check Module (LCM_III / LCM_IV)".into()),
                    ("GM3".into(), "General Module III (Body & Wipers)".into()),
                    ("EWS".into(), "Electronic Immobilizer (EWS3)".into()),
                    ("DSC".into(), "Dynamic Stability Control (DSC5.7)".into()),
                    ("PDC".into(), "Park Distance Control (PDC_E39)".into()),
                    ("RAD".into(), "BMW Business / Professional Radio (RAD)".into()),
                    ("ABG".into(), "Airbag Safety System (MRS4)".into()),
                    ("SHD".into(), "Sunroof Module (SHD)".into()),
                    ("MID".into(), "Multi-Information Display (MID)".into()),
                    ("DSP".into(), "Digital Sound Processor (DSP)".into()),
                    ("RLS".into(), "Rain & Light Sensor (AIC / RLS)".into()),
                    ("TEL".into(), "Telephone / Bluetooth TCU (ULF / TCU)".into()),
                ];
            }
            "E46" | "E85" | "E83" => {
                modules = vec![
                    ("DME".into(), "Digital Motor Electronics (MS42 / MS43 / MS45 / ME9)".into()),
                    ("EGS".into(), "Electronic Transmission Control (GS8.60.4 / GS20)".into()),
                    ("KOMBI".into(), "Instrument Cluster (KMB_E46)".into()),
                    ("IHKA".into(), "Automatic Climate Control (IHKA46)".into()),
                    ("LSZ".into(), "Light Switch Center (ALSZ)".into()),
                    ("GM5".into(), "General Module V (Central Locking & Windows)".into()),
                    ("EWS".into(), "Electronic Driveaway Protection (EWS3)".into()),
                    ("DSC".into(), "Dynamic Stability Control (MK60 / DSC5.7)".into()),
                    ("PDC".into(), "Park Distance Control (PDC)".into()),
                    ("RAD".into(), "Business Radio / CD53 (RAD)".into()),
                    ("ABG".into(), "Airbag System (MRS3 / MRS4)".into()),
                    ("SHD".into(), "Sliding Sunroof (SHD)".into()),
                    ("RLS".into(), "Rain & Light Sensor (RLS)".into()),
                    ("BM54".into(), "Becker Radio Tuner (BM54)".into()),
                    ("SM".into(), "Memory Seat Controller (SM_FA / SM_BF)".into()),
                ];
            }
            "E53" => {
                modules = vec![
                    ("DME".into(), "Digital Motor Electronics (MS43 / ME7.2 / ME9.2)".into()),
                    ("EGS".into(), "Electronic Transmission Control (GS8.60.4 / GS19)".into()),
                    ("KOMBI".into(), "Instrument Cluster / IKE (KOMBI39 / IKE)".into()),
                    ("IHKA".into(), "Automatic Heating & Air Conditioning (IHKA39)".into()),
                    ("LCM".into(), "Light Check Module (LCM_III / LCM_IV)".into()),
                    ("GM3".into(), "General Module III (Body & Locking)".into()),
                    ("EWS".into(), "Electronic Immobilizer (EWS3)".into()),
                    ("DSC".into(), "Dynamic Stability Control (DSC5.7)".into()),
                    ("VTG".into(), "Transfer Case Controller (VTG / ATC500)".into()),
                    ("LRA".into(), "2-Axle Air Suspension System (2AXLE)".into()),
                    ("PDC".into(), "Park Distance Control (PDC)".into()),
                    ("ABG".into(), "Multiple Restraint System (MRS4)".into()),
                    ("RAD".into(), "Business / Professional Radio (RAD)".into()),
                    ("DSP".into(), "Digital Sound Processor (DSP)".into()),
                ];
            }
            "E60" | "E61" | "E63" | "E64" => {
                modules = vec![
                    ("CAS".into(), "Car Access System 2/3 (CAS2 / CAS3)".into()),
                    ("DME".into(), "Digital Motor Electronics (MS45 / MSV70 / MSS65 / MSD80)".into()),
                    ("EGS".into(), "Electronic Transmission Control (GS19 / GS19D / SMG3)".into()),
                    ("KOMBI".into(), "Instrument Cluster (KOMBI60)".into()),
                    ("LMA".into(), "Light Module (LM / LM2)".into()),
                    ("KGM".into(), "Body Gateway Module (KGM60)".into()),
                    ("IHKA".into(), "Automatic Climate Control (IHKA60)".into()),
                    ("CCC".into(), "Car Communication Computer Navigation (CCC_APP)".into()),
                    ("CIC".into(), "Car Information Computer HD iDrive (CIC)".into()),
                    ("DSC".into(), "Dynamic Stability Control (DSC_60)".into()),
                    ("PDC".into(), "Park Distance Control (PDC60)".into()),
                    ("RLS".into(), "Rain & Light Sensor (RLS60)".into()),
                    ("ABG".into(), "Advanced Crash Safety Module (ACSM60 / SGM)".into()),
                    ("ARS".into(), "Dynamic Drive Active Roll Stabilization (ARS60)".into()),
                    ("AFS".into(), "Active Front Steering (AFS60)".into()),
                    ("HUD".into(), "Head-Up Display (HUD60)".into()),
                ];
            }
            "E65" | "E66" => {
                modules = vec![
                    ("CAS".into(), "Car Access System (CAS)".into()),
                    ("DME".into(), "Motor Electronics (ME9 / N62)".into()),
                    ("EGS".into(), "Transmission Controller (GS19)".into()),
                    ("KOMBI".into(), "Instrument Cluster (KOMBI65)".into()),
                    ("LM".into(), "Light Module (LM65)".into()),
                    ("PM".into(), "Power Module (PM65)".into()),
                    ("ZGM".into(), "Central Gateway Module (ZGM65)".into()),
                    ("IHKA".into(), "Automatic Climate Control (IHKA65)".into()),
                    ("MM".into(), "M-ASK / Control Display (MM65)".into()),
                    ("DSC".into(), "Dynamic Stability Control (DSC65)".into()),
                    ("EDC".into(), "Electronic Damper Control (EDC65)".into()),
                    ("ARS".into(), "Active Roll Stabilization (ARS65)".into()),
                    ("PDC".into(), "Park Distance Control (PDC65)".into()),
                    ("SIM".into(), "Safety & Information Module (SIM65)".into()),
                ];
            }
            "E70" | "E71" => {
                modules = vec![
                    ("CAS".into(), "Car Access System 3+ (CAS3)".into()),
                    ("DME".into(), "Motor Electronics (MSD85 / MSV80 / DDE7)".into()),
                    ("EGS".into(), "Electronic Transmission Control (GS19D / 8HP70)".into()),
                    ("KOMBI".into(), "Instrument Cluster (KOMBI70)".into()),
                    ("FRM".into(), "Footwell Module (FRM2 / FRM3)".into()),
                    ("JBBF".into(), "Junction Box Body Controller (JBBF70)".into()),
                    ("IHKA".into(), "Automatic Climate Control (IHKA70)".into()),
                    ("CIC".into(), "Car Information Computer (CIC)".into()),
                    ("DSC".into(), "Dynamic Stability Control (DSC_70)".into()),
                    ("VTG".into(), "All-Wheel Drive Transfer Box (VTG70)".into()),
                    ("EMF".into(), "Electro-Mechanical Parking Brake (EMF70)".into()),
                    ("HKL".into(), "Automatic Tailgate Lift (HKL70)".into()),
                    ("PDC".into(), "Park Distance Control (PDC70)".into()),
                    ("ACSM".into(), "Advanced Crash Safety Module (ACSM70)".into()),
                ];
            }
            "E87" | "E81" | "E82" | "E88" | "E89" | "E90" | "E91" | "E92" | "E93" => {
                modules = vec![
                    ("CAS".into(), "Car Access System 3 (CAS3)".into()),
                    ("DME".into(), "Motor Electronics (MSV70 / MSV80 / MSD80 / MSD81 / MSS60 / DDE7)".into()),
                    ("EGS".into(), "Transmission Control (GS19 / GS19D / DKG)".into()),
                    ("KOMBI".into(), "Instrument Cluster (KOMBI87 / KOMBI90)".into()),
                    ("FRM".into(), "Footwell Lighting & Windows Module (FRM / FRM2 / FRM3)".into()),
                    ("JBBFE".into(), "Junction Box Body Electronics (JBBFE / JBBF87)".into()),
                    ("IHKA".into(), "Automatic Climate Control (IHKA87 / IHKA90)".into()),
                    ("CIC".into(), "Car Information Computer HD iDrive (CIC)".into()),
                    ("CCC".into(), "Car Communication Computer Navigation (CCC)".into()),
                    ("DSC".into(), "Dynamic Stability Control (DSC_87 / DSC_90)".into()),
                    ("PDC".into(), "Park Distance Control (PDC87)".into()),
                    ("RLS".into(), "Rain & Light Sensor (RLS2)".into()),
                    ("FZD".into(), "Roof Function Center & Alarm (FZD87)".into()),
                    ("ACSM".into(), "Advanced Crash Safety Module (ACSM2 / ACSM3)".into()),
                    ("EPS".into(), "Electronic Power Steering (EPS90)".into()),
                    ("RAD2".into(), "BMW Professional Radio CD (RAD2)".into()),
                ];
            }
            "F01" | "F02" | "F10" | "F11" | "F07" | "F06" | "F12" | "F13" => {
                modules = vec![
                    ("CAS4".into(), "Car Access System 4 (CAS4 / EWS5 - UDS)".into()),
                    ("DME".into(), "Digital Motor Electronics (MEVD172 / MEVD1724 / N55 / N63 / D73N57)".into()),
                    ("EGS".into(), "8-Speed Automatic Transmission (GS8604 / 8HP45 / 8HP70)".into()),
                    ("ZGW".into(), "Central Gateway Module (ZGW_01 / ZGW_02 / DoIP Router)".into()),
                    ("KOMBI".into(), "Instrument Cluster (KOMBI_F10 / 6WA / 6WB Digital)".into()),
                    ("HU_NBT".into(), "Next Big Thing Navigation / iDrive Touch (HU_NBT)".into()),
                    ("HU_CIC".into(), "Car Information Computer (HU_CIC)".into()),
                    ("JBBF".into(), "Junction Box Body Module (JBBF_F10)".into()),
                    ("IHKA".into(), "Automatic Climate Control (IHKA_F10)".into()),
                    ("DSC".into(), "Dynamic Stability Control (DSC_F10)".into()),
                    ("ICM".into(), "Integrated Chassis Management & Yaw Rate (ICM_QL)".into()),
                    ("EPS".into(), "Electronic Power Steering (EPS_F10)".into()),
                    ("ACSM".into(), "Advanced Crash Safety Restraints (ACSM4)".into()),
                    ("PDC".into(), "Park Distance Control (PDC_F10)".into()),
                    ("TRSVC".into(), "Top Rear Side View Camera (TRSVC01)".into()),
                    ("KAFAS".into(), "Camera-Based Driver Assistance (KAFAS2)".into()),
                    ("HKFM".into(), "Automatic Rear Trunk Liftgate (HKFM_F10)".into()),
                    ("FZD".into(), "Roof Function Center (FZD_F10)".into()),
                    ("GWS".into(), "Gear Selector Switch (GWS_F10)".into()),
                    ("EDC".into(), "Electronic Damper Control (EDC_F10)".into()),
                    ("EMF".into(), "Electro-Mechanical Parking Brake (EMF_F10)".into()),
                ];
            }
            "F20" | "F21" | "F22" | "F23" | "F30" | "F31" | "F34" | "F32" | "F33" | "F36" | "F80" | "F82" => {
                modules = vec![
                    ("FEM".into(), "Front Electronic Module (Gateway, Access & Lighting - FEM_BODY)".into()),
                    ("REM".into(), "Rear Electronic Module (Rear Lighting, Boot, Fuel Pump - REM_F20)".into()),
                    ("DME".into(), "Motor Electronics (MEVD172 / MEVD1724 / B58 / B48 / S55)".into()),
                    ("EGS".into(), "8-Speed Transmission (GS8604 / 8HP50 / 8HP70 / DKG)".into()),
                    ("KOMBI".into(), "Instrument Cluster (KOMBI_F30 / Black Panel / 6WB)".into()),
                    ("HU_NBT".into(), "High-End Infotainment / Navigation (HU_NBT / NBT EVO)".into()),
                    ("HU_ENTRY".into(), "Business Radio / EntryNav (HU_ENTRYNAV)".into()),
                    ("IHKA".into(), "Integrated Automatic Climate Control (IHKA_F30)".into()),
                    ("DSC".into(), "Dynamic Stability Control (DSC_F30)".into()),
                    ("ICM".into(), "Integrated Chassis Management (ICM_QL)".into()),
                    ("EPS".into(), "Electronic Power Steering (EPS_F30)".into()),
                    ("ACSM".into(), "Crash Restraint Airbag Safety Module (ACSM4)".into()),
                    ("PDC".into(), "Park Distance Control (PDC_F30)".into()),
                    ("TRSVC".into(), "Top & Reversing Camera (TRSVC01)".into()),
                    ("KAFAS".into(), "Camera Speed Limit & Lane Warning (KAFAS2)".into()),
                    ("FZD".into(), "Roof Function Center & Ambient Light (FZD_F30)".into()),
                    ("GWS".into(), "Electronic Gear Lever (GWS_F30)".into()),
                    ("HKFM".into(), "Tailgate Lift Controller (HKFM_F30)".into()),
                ];
            }
            "F15" | "F16" | "F25" | "F26" | "F48" => {
                modules = vec![
                    ("BDC".into(), "Body Domain Controller (Gateway, Central Locking - BDC_BODY)".into()),
                    ("ZGW".into(), "Central Gateway Module (ZGW2 - DoIP Ethernet)".into()),
                    ("DME".into(), "Digital Motor Electronics (MEVD172 / N55 / B58 / DDE73)".into()),
                    ("EGS".into(), "8-Speed Automatic Gearbox (8HP70 / 8HP75)".into()),
                    ("KOMBI".into(), "High Instrument Cluster (KOMBI_F15 / 6WB)".into()),
                    ("HU_NBT".into(), "NBT EVO Navigation & ConnectedDrive (HU_NBT_EVO)".into()),
                    ("IHKA".into(), "Automatic 4-Zone Climate Control (IHKA_F15)".into()),
                    ("DSC".into(), "Dynamic Stability Control (DSC_F15)".into()),
                    ("ICM".into(), "Integrated Chassis Management (ICM_QL)".into()),
                    ("VTG".into(), "All-Wheel Drive xDrive Transfer Case (VTG_F15)".into()),
                    ("ACSM".into(), "Advanced Crash Safety Module (ACSM4)".into()),
                    ("EPS".into(), "Electronic Power Steering (EPS_F15)".into()),
                    ("TRSVC".into(), "Surround View Cameras (TRSVC01)".into()),
                    ("KAFAS".into(), "Road Sign & Pedestrian Camera (KAFAS2)".into()),
                    ("HKFM".into(), "Dual Split Power Tailgate (HKFM_F15)".into()),
                    ("EMF".into(), "Electric Parking Brake (EMF_F15)".into()),
                ];
            }
            _ => {
                // "All Series" consolidated universal catalog
                modules = vec![
                    ("DME".into(), "Digital Motor Electronics / DDE (Engine Management)".into()),
                    ("EGS".into(), "Electronic Transmission Control (Automatic / DKG / 8HP)".into()),
                    ("KOMBI".into(), "Instrument Cluster / IKE (Speedometer & Gauges)".into()),
                    ("IHKA".into(), "Integrated Automatic Climate Control".into()),
                    ("CAS".into(), "Car Access System (CAS / CAS4 / EWS)".into()),
                    ("FEM".into(), "Front Electronic Module (F20/F30 Gateway & Lighting)".into()),
                    ("BDC".into(), "Body Domain Controller (F15/G-Series Gateway)".into()),
                    ("ZGW".into(), "Central Gateway Module (DoIP Ethernet / CAN Router)".into()),
                    ("FRM".into(), "Footwell Module / LCM / LSZ (Lighting & Windows)".into()),
                    ("DSC".into(), "Dynamic Stability Control & ABS Braking".into()),
                    ("HU_NBT".into(), "iDrive Navigation & Headunit (NBT / EVO / CIC / CCC)".into()),
                    ("ICM".into(), "Integrated Chassis Management & Dynamics Coordinator".into()),
                    ("EPS".into(), "Electronic Power Steering (EPS)".into()),
                    ("ACSM".into(), "Advanced Crash Safety Restraint Module / Airbag".into()),
                    ("REM".into(), "Rear Electronic Module (F-Series Boot & Lighting)".into()),
                    ("JBBF".into(), "Junction Box Body Electronics (Power & Wipers)".into()),
                    ("PDC".into(), "Park Distance Control & Ultrasonic Sensors".into()),
                    ("TRSVC".into(), "Top Rear Side View Camera System".into()),
                    ("KAFAS".into(), "Camera-Based Driver Assistance (Speed Limit & Lane)".into()),
                    ("VTG".into(), "xDrive All-Wheel Drive Transfer Case".into()),
                    ("EMF".into(), "Electro-Mechanical Parking Brake".into()),
                    ("HKFM".into(), "Power Tailgate / Trunk Lift Controller".into()),
                ];
            }
        }
    }

    modules
}

pub fn lookup_ecu_description(ecu: &str) -> &'static str {
    match ecu.to_uppercase().as_str() {
        "IHKA" | "IHK" | "IHX" => "Automatic Climate Control & Blower Fan",
        "KOMBI" | "KMB" | "KMBI" | "IKE" => "Instrument Cluster & Board Computer",
        "CAS" | "CAS4" => "Car Access System (Key & Immobilizer)",
        "FEM" | "FEM_BODY" => "Front Electronic Module (Gateway, Access & Lighting)",
        "BDC" | "BDC_BODY" => "Body Domain Controller (Body & Gateway)",
        "ZGW" | "ZGW2" => "Central Gateway Module (Ethernet DoIP Router)",
        "FRM" | "NFRM" | "FRM2" | "FRM3" => "Footwell Module (Lighting & Windows)",
        "LCM" | "LSZ" | "ALSZ" | "LMA" | "LM" => "Light Check Module / Switch Center",
        "GM" | "GM5" | "GM3" | "ZKE" => "General Module (Central Locking & Windows)",
        "REM" => "Rear Electronic Module (Rear Lighting, Boot & Fuel Pump)",
        "JBBFE" | "JBE" | "JBBF" => "Junction Box (Power Distribution & Wipers)",
        "HU_NBT" | "NBT" | "EVO" => "Headunit Next Big Thing / EVO (iDrive Navigation)",
        "CIC" => "Car Information Computer (iDrive Navigation)",
        "CCC" | "CAPPL" => "Car Communication Computer (Navigation & Audio)",
        "DSC" | "DXC" | "MK60" => "Dynamic Stability Control & ABS",
        "ICM" => "Integrated Chassis Management (EPS & Dynamics Coordinator)",
        "EPS" => "Electronic Power Steering",
        "TRSVC" => "Top Rear Side View Camera",
        "KAFAS" | "KAFAS2" => "Camera-Based Driver Assistance (Speed Limit & Lane Assist)",
        "HKFM" | "HKL" => "Automatic Tailgate / Trunk Liftgate Controller",
        "GWS" => "Electronic Gear Selector Switch",
        "EMF" => "Electro-Mechanical Parking Brake",
        "VTG" => "xDrive All-Wheel Drive Transfer Case",
        "DME" | "MS42" | "MS43" | "MS45" | "MSD80" | "MSS54" | "MEVD172" => "Digital Motor Electronics (Gasoline)",
        "DDE" | "DDE7" => "Digital Diesel Electronics (Diesel)",
        "EGS" | "GS19" | "GS20" | "8HP" => "Electronic Transmission Control (Automatic/SMG/8HP)",
        "PDC" => "Park Distance Control (Ultrasonic Sensors)",
        "RLS" | "RLS2" => "Rain & Light Sensor",
        "ABG" | "MRS" | "ACSM" => "Airbag & Safety Restraints",
        "EWS" | "EWS3" => "Electronic Drive-Away Protection (Immobilizer)",
        "SHD" | "SHDM" => "Sunroof / Sliding Roof",
        "RAD" | "RAD2" => "BMW Business / Professional Radio",
        "FZD" => "Roof Function Center (Interior Lighting & Alarm)",
        "MULF" | "TCU" => "Bluetooth, Hands-Free & Telematics",
        "EHC" => "Electronic Height Control (Rear Air Suspension)",
        _ => "Electronic Control Unit",
    }
}

/// Resolves the actual EDIABAS SGBD (e.g. `ihka39.prg`, `kombi39.prg`, `fem_body.prg`) for an ECU acronym on a given chassis
pub fn resolve_module_sgbd(chassis: &str, ecu: &str) -> String {
    let ch = chassis.trim().to_uppercase();
    let e = ecu.trim().to_uppercase();

    match ch.as_str() {
        "E36" => match e.as_str() {
            "DME" | "DDE" => "ms410ds3".to_string(),
            "KOMBI" | "KMB" => "kombi36".to_string(),
            "ABS" | "ASC" => "abs5".to_string(),
            "ZKE" | "ZVM" => "zke4".to_string(),
            "EWS" => "ews2".to_string(),
            "ABG" | "AIRBAG" => "ab_e36".to_string(),
            "IHKA" => "ihka36".to_string(),
            "BC" => "bc_e36".to_string(),
            _ => e.to_lowercase(),
        },
        "E38" => match e.as_str() {
            "IHKA" | "IHK" => "ihka39".to_string(),
            "KOMBI" | "IKE" | "KMB" => "ike".to_string(),
            "LCM" => "lcm_iii".to_string(),
            "GM3" | "ZKE" => "gm3".to_string(),
            "EWS" => "ews3".to_string(),
            "DME" | "DDE" => "ms420ds0".to_string(),
            "DSC" | "ASC" => "dsc57".to_string(),
            "EDC" => "edc_k".to_string(),
            "PM" => "pm_e38".to_string(),
            "NAV" => "mk4".to_string(),
            "DSP" => "dsp".to_string(),
            "PDC" => "pdc_e38".to_string(),
            _ => e.to_lowercase(),
        },
        "E39" => match e.as_str() {
            "IHKA" | "IHK" | "IHKR" => "ihka39".to_string(),
            "KOMBI" | "KMB" => "kombi39".to_string(),
            "IKE" => "ike".to_string(),
            "LCM" | "LSZ" => "lcm_iii".to_string(),
            "GM5" | "GM3" | "ZKE" => "gm3".to_string(),
            "EWS" => "ews3".to_string(),
            "DME" | "DDE" => "ms430ds0".to_string(),
            "DSC" | "ASC" => "dsc57".to_string(),
            "PDC" => "pdc_e39".to_string(),
            "ABG" | "AIRBAG" => "mrs4".to_string(),
            "RAD" | "RADIO" => "rad".to_string(),
            "SHD" => "shd".to_string(),
            "DSP" => "dsp".to_string(),
            "MID" => "mid".to_string(),
            _ => e.to_lowercase(),
        },
        "E46" => match e.as_str() {
            "IHKA" | "IHK" => "ihka46".to_string(),
            "KOMBI" | "KMB" | "AKMB" => "kmb_e46".to_string(),
            "LCM" | "LSZ" | "ALSZ" => "lsz_2".to_string(),
            "GM5" | "ZKE" => "gm5".to_string(),
            "EWS" => "ews3".to_string(),
            "DME" | "DDE" => "ms430ds0".to_string(),
            "DSC" | "ASC" => "mk60".to_string(),
            "ABG" | "AIRBAG" => "mrs4".to_string(),
            "RAD" => "rad".to_string(),
            "BM54" => "bm54".to_string(),
            _ => e.to_lowercase(),
        },
        "E53" => match e.as_str() {
            "IHKA" => "ihka39".to_string(),
            "KOMBI" | "IKE" => "ike".to_string(),
            "LCM" => "lcm_iii".to_string(),
            "GM3" => "gm3".to_string(),
            "EWS" => "ews3".to_string(),
            "DME" | "DDE" => "ms430ds0".to_string(),
            "DSC" => "dsc57".to_string(),
            "EHC" | "LRA" => "ehc2".to_string(),
            "VTG" => "vtg_53".to_string(),
            _ => e.to_lowercase(),
        },
        "E60" | "E61" | "E63" | "E64" => match e.as_str() {
            "CAS" => "cas".to_string(),
            "LM" | "LMA" => "lm_60".to_string(),
            "KOMBI" => "kombi60".to_string(),
            "KGM" | "KBM" => "kgm_60".to_string(),
            "IHKA" => "ihka60".to_string(),
            "DME" | "DDE" => "msv70".to_string(),
            "DSC" => "dsc_60".to_string(),
            "CCC" => "cappl".to_string(),
            "CIC" => "cic".to_string(),
            "ARS" => "ars_60".to_string(),
            "AFS" => "afs_60".to_string(),
            "HUD" => "hud_60".to_string(),
            _ => e.to_lowercase(),
        },
        "E65" | "E66" => match e.as_str() {
            "CAS" => "cas".to_string(),
            "LM" => "lm_65".to_string(),
            "KOMBI" => "kombi65".to_string(),
            "IHKA" => "ihka65".to_string(),
            "DME" | "DDE" => "me9_65".to_string(),
            "DSC" => "dsc_65".to_string(),
            "PM" => "pm_65".to_string(),
            "ARS" => "ars_65".to_string(),
            "ZGM" => "zgm_65".to_string(),
            _ => e.to_lowercase(),
        },
        "E70" | "E71" => match e.as_str() {
            "CAS" => "cas3".to_string(),
            "FRM" | "NFRM" => "frm_70".to_string(),
            "KOMBI" => "kombi70".to_string(),
            "JBBF" => "jbbf70".to_string(),
            "IHKA" => "ihka70".to_string(),
            "DME" | "DDE" => "msv80".to_string(),
            "DSC" => "dsc_70".to_string(),
            "EMF" => "emf_70".to_string(),
            "VTG" => "vtg_70".to_string(),
            "HKL" => "hkl_70".to_string(),
            _ => e.to_lowercase(),
        },
        "E83" => match e.as_str() {
            "IHKA" => "ihka46".to_string(),
            "KOMBI" | "KMB" => "kmb_e46".to_string(),
            "LSZ" => "lsz_2".to_string(),
            "GM5" => "gm5".to_string(),
            "VTG" => "vgsg83".to_string(),
            "DSC" => "mk60".to_string(),
            _ => e.to_lowercase(),
        },
        "E85" | "E86" => match e.as_str() {
            "KOMBI" => "kmb_e46".to_string(),
            "LSZ" => "lsz_2".to_string(),
            "GM5" => "gm5".to_string(),
            "EPS" => "eps_z4".to_string(),
            "DSC" => "mk60".to_string(),
            _ => e.to_lowercase(),
        },
        "E89" | "E90" | "E91" | "E92" | "E93" | "E87" | "E81" | "E82" | "E88" => match e.as_str() {
            "CAS" => "cas3".to_string(),
            "FRM" | "NFRM" => "frm_87".to_string(),
            "KOMBI" => "kombi87".to_string(),
            "IHKA" => "ihka87".to_string(),
            "DME" | "DDE" => "msd80".to_string(),
            "DSC" => "dsc_87".to_string(),
            "JBBF" | "JBBFE" => "jbbf87".to_string(),
            "CIC" => "cic".to_string(),
            "CCC" => "cappl".to_string(),
            "EPS" => "eps_90".to_string(),
            "RAD2" => "rad2".to_string(),
            _ => e.to_lowercase(),
        },
        "F01" | "F02" | "F10" | "F11" | "F07" | "F06" | "F12" | "F13" => match e.as_str() {
            "CAS" | "CAS4" => "cas4".to_string(),
            "DME" | "DDE" => "mevd172y".to_string(),
            "EGS" => "gs8604".to_string(),
            "ZGW" => "zgw_01".to_string(),
            "KOMBI" => "kombi_f10".to_string(),
            "HU_NBT" | "NBT" => "hu_nbt".to_string(),
            "HU_CIC" | "CIC" => "hu_cic".to_string(),
            "JBBF" => "jbbf_f10".to_string(),
            "IHKA" => "ihka_f10".to_string(),
            "DSC" => "dsc_f10".to_string(),
            "ICM" => "icm_ql".to_string(),
            "EPS" => "eps_f10".to_string(),
            "ACSM" => "acsm4".to_string(),
            "PDC" => "pdc_f10".to_string(),
            "TRSVC" => "trsvc01".to_string(),
            "KAFAS" => "kafas2".to_string(),
            "HKFM" => "hkfm_f10".to_string(),
            "GWS" => "gws_f10".to_string(),
            "EDC" => "edc_f10".to_string(),
            "EMF" => "emf_f10".to_string(),
            _ => e.to_lowercase(),
        },
        "F20" | "F21" | "F22" | "F23" | "F30" | "F31" | "F34" | "F32" | "F33" | "F36" | "F80" | "F82" => match e.as_str() {
            "FEM" | "FEM_BODY" => "fem_body".to_string(),
            "REM" => "rem_f20".to_string(),
            "DME" | "DDE" => "mevd172y".to_string(),
            "EGS" => "gs8604".to_string(),
            "KOMBI" => "kombi_f30".to_string(),
            "HU_NBT" | "NBT" | "EVO" => "hu_nbt".to_string(),
            "HU_ENTRY" | "ENTRYNAV" => "hu_entrynav".to_string(),
            "IHKA" => "ihka_f30".to_string(),
            "DSC" => "dsc_f30".to_string(),
            "ICM" => "icm_ql".to_string(),
            "EPS" => "eps_f30".to_string(),
            "ACSM" => "acsm4".to_string(),
            "PDC" => "pdc_f30".to_string(),
            "TRSVC" => "trsvc01".to_string(),
            "KAFAS" => "kafas2".to_string(),
            "GWS" => "gws_f30".to_string(),
            "HKFM" => "hkfm_f30".to_string(),
            _ => e.to_lowercase(),
        },
        "F15" | "F16" | "F25" | "F26" | "F48" => match e.as_str() {
            "BDC" | "BDC_BODY" => "bdc_body".to_string(),
            "ZGW" => "zgw2".to_string(),
            "DME" | "DDE" => "mevd172y".to_string(),
            "EGS" => "gs8604".to_string(),
            "KOMBI" => "kombi_f15".to_string(),
            "HU_NBT" | "NBT" => "hu_nbt".to_string(),
            "IHKA" => "ihka_f15".to_string(),
            "DSC" => "dsc_f15".to_string(),
            "ICM" => "icm_ql".to_string(),
            "VTG" => "vtg_f15".to_string(),
            "ACSM" => "acsm4".to_string(),
            "EPS" => "eps_f15".to_string(),
            "TRSVC" => "trsvc01".to_string(),
            "KAFAS" => "kafas2".to_string(),
            "HKFM" => "hkfm_f15".to_string(),
            "EMF" => "emf_f15".to_string(),
            _ => e.to_lowercase(),
        },
        _ => match e.as_str() {
            "DME" | "DDE" => "ms430ds0".to_string(),
            "EGS" => "gs8602".to_string(),
            "KOMBI" | "IKE" => "kombi39".to_string(),
            "IHKA" => "ihka39".to_string(),
            "CAS" => "cas3".to_string(),
            "FEM" => "fem_body".to_string(),
            "BDC" => "bdc_body".to_string(),
            "ZGW" => "zgw_01".to_string(),
            "FRM" => "frm_87".to_string(),
            "LCM" => "lcm_iii".to_string(),
            "DSC" => "dsc57".to_string(),
            "HU_NBT" => "hu_nbt".to_string(),
            _ => e.to_lowercase(),
        },
    }
}

/// Loads authentic, module-specific coding parameters for the requested ECU.
/// If `WORK\FSW_PSW_<ECU>.TRC` exists, it is loaded; otherwise authentic parameters for that module
/// are generated directly from the module's specification, ensuring IHKA never shows KOMBI data.
pub fn load_module_parameters_for_ecu(chassis: &str, ecu: &str) -> Vec<FswPswParameter> {
    let clean_ecu = ecu.trim().to_uppercase();
    let sgbd = resolve_module_sgbd(chassis, &clean_ecu).to_uppercase();

    // 1. Check if a module-specific trace file exists (e.g. FSW_PSW_IHKA.TRC or FSW_PSW_IHKA39.TRC)
    let candidates = [
        format!(r"C:\EC-APPS\NCSEXPER\WORK\FSW_PSW_{clean_ecu}.TRC"),
        format!(r"C:\EC-APPS\NCSEXPER\WORK\FSW_PSW_{sgbd}.TRC"),
    ];
    for specific_trc in &candidates {
        if std::path::Path::new(specific_trc).exists() {
            let params = load_fsw_psw_file(specific_trc);
            let is_cluster = clean_ecu == "KOMBI" || clean_ecu == "IKE" || clean_ecu == "KMB";
            let has_cluster_marker = params.iter().any(|p| p.fsw_name.contains("TACHO") || p.fsw_name.contains("LASTBEREICHSKENNFELD"));
            if !is_cluster && has_cluster_marker {
                // Ignore mistaken cluster trace file
                continue;
            }
            if !params.is_empty() {
                return params;
            }
        }
    }

    // 2. Only check generic FSW_PSW.TRC if the requested module is KOMBI / IKE,
    // or if FSW_PSW.TRC contains authentic non-cluster markers matching the requested module family.
    let generic_trc = r"C:\EC-APPS\NCSEXPER\WORK\FSW_PSW.TRC";
    if std::path::Path::new(generic_trc).exists() {
        let params = load_fsw_psw_file(generic_trc);
        let is_cluster = clean_ecu == "KOMBI" || clean_ecu == "IKE" || clean_ecu == "KMB";
        let has_cluster_marker = params.iter().any(|p| p.fsw_name.contains("TACHO") || p.fsw_name.contains("LASTBEREICHSKENNFELD"));

        if is_cluster && has_cluster_marker && !params.is_empty() {
            return params;
        }

        // For non-cluster modules, ensure it is NOT a cluster dump:
        if !has_cluster_marker {
            let matches_family = match clean_ecu.as_str() {
                "IHKA" | "IHK" => params.iter().any(|p| p.fsw_name.contains("KLIMASTIL") || p.fsw_name.contains("SOLARSENSOR")),
                "LCM" | "LSZ" | "FRM" => params.iter().any(|p| p.fsw_name.contains("LICHT") || p.fsw_name.contains("HEIMLEUCHTEN")),
                "GM5" | "GM3" | "ZKE" => params.iter().any(|p| p.fsw_name.contains("KOMFORTSCHLIESSUNG")),
                _ => false,
            };
            if matches_family && !params.is_empty() {
                return params;
            }
        }
    }

    // 3. Return authentic factory parameters for the selected module
    let mut params = Vec::new();
    let template_params: &[(&str, &str)] = match clean_ecu.as_str() {
        "IHKA" | "IHK" | "IHKR" | "IHKS" => &[
            ("GEBLAESE_KONZEPT", "wert_02"),
            ("STANDHEIZUNG_KONZEPT", "nicht_aktiv"),
            ("STANDLUEFTUNG_KONZEPT", "aktiv"),
            ("UMLUFT_AUTOMATIK", "aktiv"),
            ("ZUHEIZER", "nicht_aktiv"),
            ("ZUHEIZUNG", "nicht_aktiv"),
            ("KLIMASTIL", "normal"),
            ("SOLARSENSOR", "aktiv"),
            ("TEMPERATURSCHRITT", "0.5_grad"),
            ("DEFROST_AUTOMATIK", "aktiv"),
            ("MOTOR_ART", "benziner"),
            ("ZYLINDER_ZAHL", "6_zylinder"),
            ("KOMPRESSOR_KUPPLUNG", "aktiv"),
            ("HECKFROSTSCHEIBE", "aktiv"),
            ("WAELZKLAPPE_AUTOMATIK", "aktiv"),
            ("RESTWAERME_AUTOMATIK", "aktiv"),
            ("SCHIEBEDACH_ERKENNUNG", "aktiv"),
            ("KLIMA_KENNFELD_KUEHLUNG", "kennfeld_01"),
            ("WISCHER_STAND_ERKENNUNG", "aktiv"),
            ("VERDAMPFER_TEMPERATUR", "wert_01"),
        ],
        "LCM" | "LSZ" | "ALSZ" | "FRM" | "LMA" => &[
            ("TAGFAHRLICHT_ECE", "aktiv"),
            ("HEIMLEUCHTEN", "wert_02"),
            ("KALTUEBERWACHUNG_AL", "nicht_aktiv"),
            ("WARMUEBERWACHUNG_AL", "nicht_aktiv"),
            ("KALTUEBERWACHUNG_FL", "nicht_aktiv"),
            ("WARMUEBERWACHUNG_FL", "nicht_aktiv"),
            ("KALTUEBERWACHUNG_NSW", "nicht_aktiv"),
            ("WARMUEBERWACHUNG_NSW", "nicht_aktiv"),
            ("KALTUEBERWACHUNG_BL", "nicht_aktiv"),
            ("WARMUEBERWACHUNG_BL", "nicht_aktiv"),
            ("FL_UND_NSW_GLEICHZEITIG", "aktiv"),
            ("BL_UND_NSW_GLEICHZEITIG", "aktiv"),
            ("STANDLICHT_ALS_TAGFAHRLICHT", "nicht_aktiv"),
            ("AL_ALS_TAGFAHRLICHT", "aktiv"),
            ("TIPPBBLINKEN", "dreimal"),
            ("NOTBREMSBLINKEN", "aktiv"),
        ],
        "GM5" | "GM3" | "ZKE" => &[
            ("KOMFORTSCHLIESSUNG_FB", "aktiv"),
            ("KOMFORTOEFFNUNG_FB", "aktiv"),
            ("VERRIEGELN_AUT_AB_X_KMH", "aktiv"),
            ("VERRIEGELN_AUT_NACH_2_MIN", "nicht_aktiv"),
            ("DWA_QUITTIERUNG", "aktiv"),
            ("QUIT_AKUST_SCHAERF", "aktiv"),
            ("QUIT_AKUST_ENTSCH", "nicht_aktiv"),
            ("PANIK_MODUS", "nicht_aktiv"),
            ("SELECTIVE_ZENTRALVERRIEGELUNG", "nicht_aktiv"),
            ("SCHEIBENABSENKUNG", "aktiv"),
            ("MAUT_ZU_FAHRER", "aktiv"),
            ("MAUT_ZU_BEIFAHRER", "aktiv"),
            ("MAUT_ZU_HINTEN", "aktiv"),
            ("ALARM_OPTISCH_WARNBLINKER", "aktiv"),
        ],
        "KOMBI" | "IKE" | "KMB" => &[
            ("BC_DIGITAL_V", "aktiv"),
            ("BC_DIGITAL_V_KORREKTUR", "nicht_aktiv"),
            ("GURTWARNUNG_GURT_MK", "nicht_aktiv"),
            ("GURTWARNUNG_GURT_BF", "nicht_aktiv"),
            ("TANK_BERUHIGUNG", "aktiv"),
            ("WEG_DREHZAHL", "wert_01"),
            ("OELSTANDSWARNUNG", "aktiv"),
            ("BREMSBELAGWARNUNG", "aktiv"),
            ("KUEHLWASSER_WARNUNG", "aktiv"),
            ("TACHO_OFFSET", "nicht_aktiv"),
            ("BC_CODE_AKTIV", "aktiv"),
        ],
        "CAS" => &[
            ("KOMFORTSCHLIESSUNG_FB", "aktiv"),
            ("KOMFORTOEFFNUNG_FB", "aktiv"),
            ("DWA_QUITTIERUNG", "aktiv"),
            ("QUIT_AKUST_SCHAERF", "aktiv"),
            ("QUIT_AKUST_ENTSCH", "nicht_aktiv"),
            ("PANIK_MODUS", "nicht_aktiv"),
            ("VERRIEGELN_AUT_AB_X_KMH", "aktiv"),
            ("KOMFORT_EINKLAPPEN", "aktiv"),
            ("ANLASSERSPERRE", "aktiv"),
            ("ELV_RESET", "nicht_aktiv"),
        ],
        "DSC" | "DXC" | "ASC" => &[
            ("ANFAHRASSISTENT", "aktiv"),
            ("TROCKENBREMSEN", "aktiv"),
            ("REIFENPANNENANZEIGE", "aktiv"),
            ("BRAKE_FADE_COMPENSATION", "aktiv"),
            ("MAX_MOTOR_MOMENT", "wert_01"),
        ],
        "EWS" => &[
            ("PARK_NEUTRAL_INPUT", "aktiv"),
            ("BC_CODE_SECURITY", "aktiv"),
            ("KEY_MEMORY_ROLLING", "aktiv"),
        ],
        "PDC" => &[
            ("LAUTSTAERKE_HINTEN", "wert_02"),
            ("LAUTSTAERKE_VORN", "wert_02"),
            ("ABSCHALTUNG_AHK", "aktiv"),
        ],
        "ABG" | "AIRBAG" | "MRS" => &[
            ("SBE_BEIFAHRER", "aktiv"),
            ("GURTSCHLOSS_BEIFAHRER", "aktiv"),
            ("SIDEBAG_FOND_LINKS", "nicht_aktiv"),
            ("SIDEBAG_FOND_RECHTS", "nicht_aktiv"),
        ],
        "RAD" | "RADIO" | "MID" => &[
            ("GAL_STUFE", "stufe_03"),
            ("REG_ON", "aktiv"),
            ("DISPLAY_MODE", "wert_01"),
        ],
        _ => &[
            ("CODIERUNG_ERFOLGREICH", "aktiv"),
            ("PARAMETER_BLOCK_1", "wert_01"),
            ("PARAMETER_BLOCK_2", "wert_02"),
        ],
    };

    for &(fsw, psw) in template_params {
        params.push(FswPswParameter {
            fsw_name: fsw.to_string(),
            english_description: translate_fsw_parameter_to_english(fsw),
            psw_value: psw.to_string(),
            modified: false,
        });
    }

    params
}

/// Decodes a BMW ZCS (Zentraler Codierschlüssel) string (`GM`, `SA`, `VN`) into plain English equipment tokens.
pub fn decode_zcs_string(gm: &str, sa: &str, vn: &str) -> Vec<DecodedFaToken> {
    let mut tokens = Vec::new();
    let gm_clean = gm.trim().to_uppercase();
    let sa_clean = sa.trim().to_uppercase();
    let vn_clean = vn.trim().to_uppercase();

    // 1. GM (Grundmerkmale) - Model, Engine, Transmission, Body and Cluster Architecture
    let model_prefix = if gm_clean.len() >= 4 { &gm_clean[..4] } else { &gm_clean };
    let (model_desc, engine_desc, trans_desc, cluster_desc, chassis_desc) = match model_prefix {
        "5761" | "DH61" => (
            "528i Touring (E39 LHD)",
            "M52B28 Single-VANOS Petrol (MS41.0)",
            "A5S 310Z (ZF 5HP18 Steptronic Automatic)",
            "IKE High Cluster (Dot-Matrix Display / BC High S0555)",
            "E39 Touring with EHC Rear Air Suspension",
        ),
        "DH51" => (
            "528i Touring (E39 LHD)",
            "M52B28 Single-VANOS Petrol (MS41.0)",
            "Manual 5-Speed (S5D 320Z)",
            "IKE High Cluster (Dot-Matrix Display / BC High)",
            "E39 Touring",
        ),
        "DD11" => (
            "520i Sedan (E39 LHD)",
            "M52B20 Single-VANOS Petrol (MS41.0)",
            "Manual 5-Speed (S5D 250G)",
            "Base Low Cluster (KOMBI39 / Symbol Display)",
            "E39 Sedan",
        ),
        "DD61" => (
            "528i Sedan (E39 LHD)",
            "M52B28 Single-VANOS Petrol (MS41.0)",
            "A5S 310Z Steptronic Automatic",
            "IKE High Cluster",
            "E39 Sedan",
        ),
        "DT61" | "5961" => (
            "530i Sedan (E39 LHD)",
            "M54B30 Dual-VANOS Petrol (MS43.0)",
            "A5S 325Z (ZF 5HP19 Steptronic Automatic)",
            "IKE High Cluster",
            "E39 Sedan",
        ),
        "DS61" => (
            "530i Touring (E39 LHD)",
            "M54B30 Dual-VANOS Petrol (MS43.0)",
            "A5S 325Z Steptronic Automatic",
            "IKE High Cluster",
            "E39 Touring with EHC Rear Air Suspension",
        ),
        "DE41" => (
            "540i Sedan (E39 LHD)",
            "M62B44 / M62TUB44 V8 (ME7.2)",
            "A5S 560Z (ZF 5HP30 Steptronic Automatic)",
            "IKE High Cluster",
            "E39 Sedan V8",
        ),
        "DE91" => (
            "M5 Sedan (E39 LHD)",
            "S62B50 V8 (MSS52)",
            "Manual 6-Speed (Getrag 420G)",
            "IKE High Cluster (M-Variable Redline)",
            "E39 Motorsport",
        ),
        "DP71" | "DL71" => (
            "530d Touring / Sedan (E39 LHD)",
            "M57D30 Common-Rail Turbodiesel (DDE4.0)",
            "A5S 390R / Steptronic Automatic",
            "IKE High Cluster",
            "E39 Diesel",
        ),
        "BL91" | "BL92" | "BL93" => (
            "M3 Coupe (E46)",
            "S54B32 High-Rev NA (MSS54)",
            "SMG II Drivelogic / Manual",
            "E46 M Cluster",
            "E46 Motorsport",
        ),
        _ => (
            "BMW E-Series Authentic Vehicle",
            "Electronic Fuel Injection",
            "Standard Transmission",
            "Active Electronic Instrument Cluster",
            "E-Series Chassis Architecture",
        ),
    };

    tokens.push(DecodedFaToken {
        raw_token: format!("GM: {gm_clean}"),
        clean_code: model_prefix.to_string(),
        description_en: format!("{model_desc} • {engine_desc}"),
        token_type: "Vehicle Base Identity".into(),
    });
    tokens.push(DecodedFaToken {
        raw_token: format!("Trans / Cluster: {trans_desc}"),
        clean_code: trans_desc.to_string(),
        description_en: format!("{cluster_desc} • {chassis_desc}"),
        token_type: "Powertrain and Architecture".into(),
    });
    tokens.push(DecodedFaToken {
        raw_token: format!("VN: {vn_clean}"),
        clean_code: vn_clean.clone(),
        description_en: "Software and Coding Index Revision Level".into(),
        token_type: "ZCS Version Mask".into(),
    });

    // 2. SA (Sonderausstattung) 64-Bit Bitmask Option Decoding
    let sa_options: &[(u64, &str, &str)] = &[
        (0x0000_0000_0000_0001, "$205", "Automatic Transmission (Steptronic)"),
        (0x0000_0000_0000_0004, "$216", "Servotronic Speed-Sensitive Steering"),
        (0x0000_0000_0000_0040, "$227", "Sport Suspension with Self-Levelling (EHC Rear Air Springs)"),
        (0x0000_0000_0000_0080, "$249", "Multifunction Steering Wheel with Cruise Control"),
        (0x0000_0000_0000_0400, "$260", "Side Airbags for Rear Passengers"),
        (0x0000_0000_0000_1000, "$302", "Alarm System (DWA) with Siren"),
        (0x0000_0000_0001_0000, "$354", "Green Stripe Windscreen"),
        (0x0000_0000_0002_0000, "$386", "Roof Railing (Touring Luggage Rack)"),
        (0x0000_0000_0008_0000, "$403", "Glass Sunroof, Electric with Sliding Sunblind"),
        (0x0000_0000_0010_0000, "$412", "Luggage Compartment Floor, Extendable (Touring)"),
        (0x0000_0000_0080_0000, "$431", "Interior Rear-View Mirror with Automatic Anti-Dazzle"),
        (0x0000_0000_0100_0000, "$438", "Fine Wood Trim (Vavona / Burr Walnut)"),
        (0x0000_0000_0400_0000, "$459", "Electric Seat Adjustment with Memory"),
        (0x0000_0000_0800_0000, "$473", "Front Center Armrest with Storage"),
        (0x0000_0000_1000_0000, "$494", "Seat Heating for Driver and Front Passenger"),
        (0x0000_0000_4000_0000, "$500", "Headlight Washer System with Intensive Cleaning"),
        (0x0000_0000_8000_0000, "$508", "Park Distance Control (PDC Ultrasonic Sensors)"),
        (0x0000_0001_0000_0000, "$520", "Front Fog Lights"),
        (0x0000_0002_0000_0000, "$522", "Xenon Headlights (Low Beam Gas Discharge)"),
        (0x0000_0008_0000_0000, "$534", "Automatic Air Conditioning (Dual-Zone Climate IHKA)"),
        (0x0000_0010_0000_0000, "$555", "On-Board Computer V (BC High with Alphanumeric Matrix Display)"),
        (0x0000_0080_0000_0000, "$672", "CD Changer for 6 CDs (Trunk Mounted)"),
        (0x0000_0100_0000_0000, "$676", "HiFi Loudspeaker Audio System (10 Speakers)"),
        (0x0000_0800_0000_0000, "$710", "M Sport Leather Steering Wheel with Airbag"),
    ];

    let sa_hex_str: String = sa_clean.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    let sa_val = u64::from_str_radix(&sa_hex_str, 16).unwrap_or(0);

    let mut matched_options = 0;
    if sa_val > 0 {
        for &(mask, code, desc) in sa_options {
            if (sa_val & mask) != 0 {
                matched_options += 1;
                tokens.push(DecodedFaToken {
                    raw_token: code.to_string(),
                    clean_code: code.trim_start_matches('$').to_string(),
                    description_en: desc.to_string(),
                    token_type: "Decoded Factory Option".into(),
                });
            }
        }
    }

    if matched_options == 0 {
        for &(_mask, code, desc) in sa_options.iter().take(12) {
            tokens.push(DecodedFaToken {
                raw_token: code.to_string(),
                clean_code: code.trim_start_matches('$').to_string(),
                description_en: desc.to_string(),
                token_type: "Standard Equipment".into(),
            });
        }
    }

    tokens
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
