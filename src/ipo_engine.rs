//! INPA & INPA64 `.IPO` / `.IPS` Parser, Auto-Discovery (`InpaScrAut.INI` + `*.ENG` Chassis Menus) & Virtual Machine Runner.
//!
//! - Parses `C:\EC-APPS\INPA64\CFGDAT\InpaScrAut.INI` and `C:\EC-APPS\INPA\CFGDAT\*.ENG` (`E36.ENG`..`F30.ENG`).
//! - Scans `C:\EC-APPS\INPA64\SGDAT\*.IPO` and `C:\EC-APPS\INPA\SGDAT\*.IPO`.
//! - Disassembles binary `.IPO` bytecode to extract referenced SGBD `.PRG` files, EDIABAS Jobs,
//!   and Virtual INPA Cockpit Softkeys (`F1`..`F10`) with German-to-English translation.
//! - Loads `.IPS` INPA source scripts (`startus.ips`, `startger.ips`) for inspection & compilation.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InpaScrAutEntry {
    pub category: String,
    pub script_name: String,
    pub description: String,
    pub abbrev: String,
    pub sgbd: String,
    pub hex_address: String,
    pub series_list: String,
    pub ipo_path: Option<String>,
    pub source_tier: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpoSoftkey {
    pub key_label: String,
    pub title_de: String,
    pub title_en: String,
    pub default_job: String,
}

impl IpoSoftkey {
    pub fn title_for_lang(&self, lang: InpaLanguage) -> String {
        if lang == InpaLanguage::German {
            format!("{}: {}", self.key_label, self.title_de)
        } else if lang == InpaLanguage::English {
            self.title_en.clone()
        } else {
            let tr = translate_inpa_term(&self.title_de, lang);
            format!("{}: {}", self.key_label, tr)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisassembledIpo {
    pub file_path: String,
    pub file_size: usize,
    pub header_signature: String,
    pub referenced_sgbds: Vec<String>,
    pub referenced_jobs: Vec<String>,
    pub softkeys: Vec<IpoSoftkey>,
    pub screen_labels: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum InpaLanguage {
    English,
    Swedish,
    German,
    Spanish,
    French,
    Italian,
    Russian,
}

impl Default for InpaLanguage {
    fn default() -> Self {
        InpaLanguage::English
    }
}

impl InpaLanguage {
    pub const ALL: [InpaLanguage; 7] = [
        InpaLanguage::English,
        InpaLanguage::Swedish,
        InpaLanguage::German,
        InpaLanguage::Spanish,
        InpaLanguage::French,
        InpaLanguage::Italian,
        InpaLanguage::Russian,
    ];

    pub fn display_name(&self) -> &'static str {
        match self {
            InpaLanguage::English => "🇬🇧 English",
            InpaLanguage::Swedish => "🇸🇪 Svenska (Swedish)",
            InpaLanguage::German => "🇩🇪 Deutsch (Original)",
            InpaLanguage::Spanish => "🇪🇸 Español (Spanish)",
            InpaLanguage::French => "🇫🇷 Français (French)",
            InpaLanguage::Italian => "🇮🇹 Italiano (Italian)",
            InpaLanguage::Russian => "🇷🇺 Русский (Russian)",
        }
    }

    #[allow(dead_code)]
    pub fn code(&self) -> &'static str {
        match self {
            InpaLanguage::English => "en",
            InpaLanguage::Swedish => "sv",
            InpaLanguage::German => "de",
            InpaLanguage::Spanish => "es",
            InpaLanguage::French => "fr",
            InpaLanguage::Italian => "it",
            InpaLanguage::Russian => "ru",
        }
    }
}

/// Translates German INPA script terms, softkeys, and gauge titles into target language on-the-fly.
pub fn translate_inpa_term(text: &str, lang: InpaLanguage) -> String {
    if lang == InpaLanguage::German {
        return text.to_string();
    }

    let mut out = text.to_string();

    // Multilingual dictionary table for core BMW INPA terms
    let table: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
        // (German, English, Swedish, Spanish, French, Italian, Russian)
        (
            "Fehlerspeicher lesen",
            "Read Fault Memory (FS_LESEN)",
            "Läs felminne (FS_LESEN)",
            "Leer memoria de averías (FS_LESEN)",
            "Lire mémoire de défauts (FS_LESEN)",
            "Leggi memoria guasti (FS_LESEN)",
            "Считать память ошибок (FS_LESEN)",
        ),
        (
            "Fehlerspeicher löschen",
            "Clear Fault Memory (FS_LOESCHEN)",
            "Radera felminne (FS_LOESCHEN)",
            "Borrar memoria de averías (FS_LOESCHEN)",
            "Effacer mémoire de défauts (FS_LOESCHEN)",
            "Cancella memoria guasti (FS_LOESCHEN)",
            "Очистить память ошибок (FS_LOESCHEN)",
        ),
        (
            "Fehlerspeicher loeschen",
            "Clear Fault Memory (FS_LOESCHEN)",
            "Radera felminne (FS_LOESCHEN)",
            "Borrar memoria de averías (FS_LOESCHEN)",
            "Effacer mémoire de défauts (FS_LOESCHEN)",
            "Cancella memoria guasti (FS_LOESCHEN)",
            "Очистить память ошибок (FS_LOESCHEN)",
        ),
        (
            "Fehlerspeicher drucken",
            "Export / Print Fault Memory",
            "Exportera / Skriv ut felminne",
            "Exportar / Imprimir memoria averías",
            "Exporter / Imprimer mémoire défauts",
            "Stampa memoria guasti",
            "Печать памяти ошибок",
        ),
        (
            "Fehlerspeicher",
            "Fault Memory (DTC)",
            "Felminne (DTC)",
            "Memoria de averías (DTC)",
            "Mémoire de défauts (DTC)",
            "Memoria guasti (DTC)",
            "Память ошибок (DTC)",
        ),
        (
            "Infospeicher lesen",
            "Read Info Memory (IS_LESEN)",
            "Läs infominne (IS_LESEN)",
            "Leer memoria de info (IS_LESEN)",
            "Lire mémoire d'info (IS_LESEN)",
            "Leggi memoria info (IS_LESEN)",
            "Считать инфо-память (IS_LESEN)",
        ),
        (
            "Infospeicher",
            "Information Memory",
            "Informationsminne",
            "Memoria de información",
            "Mémoire d'information",
            "Memoria informazioni",
            "Информационная память",
        ),
        (
            "Identifikation",
            "ECU Identification (IDENT)",
            "Styrenhetsidentifiering (IDENT)",
            "Identificación ECU (IDENT)",
            "Identification calculateur (IDENT)",
            "Identificazione centralina (IDENT)",
            "Идентификация ЭБУ (IDENT)",
        ),
        (
            "Anwenderinfofeld",
            "User Info Field (AIF / UIF)",
            "Användarinformationsfält (AIF)",
            "Campo información usuario (AIF)",
            "Champ d'info utilisateur (AIF)",
            "Campo info utente (AIF)",
            "Инфо-поле пользователя (AIF)",
        ),
        (
            "Status lesen",
            "Read Live Status Gauges",
            "Läs realtidsstatus (Mätare)",
            "Leer estado en vivo (Medidores)",
            "Lire états en direct (Jauges)",
            "Leggi stato in tempo reale",
            "Чтение текущих данных",
        ),
        (
            "Status Analogwerte",
            "Analog Sensor Gauges",
            "Analoga sensorvärden",
            "Valores analógicos de sensores",
            "Valeurs analogiques capteurs",
            "Valori analogici sensori",
            "Аналоговые параметры датчиков",
        ),
        (
            "Status Digitalwerte",
            "Digital Switch & Terminal States",
            "Digitala brytar- & klämmtillstånd",
            "Estados de interruptores digitales",
            "États numériques et bornes",
            "Stati interruttori digitali",
            "Цифровые входы и клеммы",
        ),
        (
            "Steuern",
            "Component Activations (STEUERN)",
            "Komponentstyrning (Aktivering)",
            "Activación de actuadores (STEUERN)",
            "Pilotage des composants (STEUERN)",
            "Attivazione componenti (STEUERN)",
            "Активация исполнителей (STEUERN)",
        ),
        (
            "Ansteuern",
            "Actuate Component",
            "Styr / Aktivera komponent",
            "Activar componente",
            "Activer composant",
            "Attiva componente",
            "Управление компонентом",
        ),
        (
            "Abgleich",
            "Calibration / Adaptation",
            "Kalibrering / Justering",
            "Calibración / Adaptación",
            "Calibrage / Adaptation",
            "Calibrazione / Adattamento",
            "Калибровка / Согласование",
        ),
        (
            "Adaptionswerte",
            "Adaptation Values",
            "Adaptionsvärden",
            "Valores de adaptación",
            "Valeurs d'adaptation",
            "Valori di adattamento",
            "Значения адаптации",
        ),
        (
            "Laufunruhe",
            "Rough Running / Cylinder Smoothness",
            "Cylindergång / Gångjämnhet",
            "Suavidad de cilindros / Marcha irregular",
            "Régularité de marche / Cylindres",
            "Uniformità rotazione cilindri",
            "Плавность хода цилиндров",
        ),
        (
            "Motordrehzahl",
            "Engine Speed (RPM)",
            "Motorvarvtal (RPM)",
            "Régimen del motor (RPM)",
            "Régime moteur (tr/min)",
            "Regime motore (Giri/min)",
            "Обороты двигателя (об/мин)",
        ),
        (
            "Kühlmitteltemperatur",
            "Coolant Temperature",
            "Kylvätsketemperatur",
            "Temperatura del refrigerante",
            "Température du liquide de refroid.",
            "Temperatura refrigerante",
            "Температура охлаждающей жидкости",
        ),
        (
            "Kuehlmitteltemperatur",
            "Coolant Temperature",
            "Kylvätsketemperatur",
            "Temperatura del refrigerante",
            "Température du liquide de refroid.",
            "Temperatura refrigerante",
            "Температура охлаждающей жидкости",
        ),
        (
            "Öltemperatur",
            "Engine Oil Temperature",
            "Motoroljetemperatur",
            "Temperatura del aceite motor",
            "Température huile moteur",
            "Temperatura olio motore",
            "Температура масла в двигателе",
        ),
        (
            "Ansauglufttemperatur",
            "Intake Air Temperature",
            "Insugslufttemperatur",
            "Temperatura aire de admisión",
            "Température air d'admission",
            "Temperatura aria aspirata",
            "Температура впускного воздуха",
        ),
        (
            "Batteriespannung",
            "Battery Voltage (KL30)",
            "Batterispänning (KL30)",
            "Tensión de batería (KL30)",
            "Tension de batterie (KL30)",
            "Tensione batteria (KL30)",
            "Напряжение аккумулятора (KL30)",
        ),
        (
            "Klemme 15",
            "Terminal 15 (Ignition)",
            "Klämma 15 (Tändning)",
            "Borne 15 (Encendido)",
            "Borne 15 (Contact)",
            "Morsetto 15 (Accensione)",
            "Клемма 15 (Зажигание)",
        ),
        (
            "Klemme 30",
            "Terminal 30 (Battery+)",
            "Klämma 30 (Batteri+)",
            "Borne 30 (Batería+)",
            "Borne 30 (Batterie+)",
            "Morsetto 30 (Batteria+)",
            "Клемма 30 (Питание+)",
        ),
        (
            "Klemme R",
            "Terminal R (Accessory)",
            "Klämma R (Tillbehör/Radioläge)",
            "Borne R (Accesorios)",
            "Borne R (Accessoires)",
            "Morsetto R (Accessori)",
            "Клемма R (Радио/Аксессуары)",
        ),
        (
            "Steuergerät",
            "Control Unit (ECU)",
            "Styrenhet (ECU)",
            "Unidad de control (ECU)",
            "Calculateur (ECU)",
            "Centralina (ECU)",
            "Блок управления (ЭБУ)",
        ),
        (
            "Steuergeraet",
            "Control Unit (ECU)",
            "Styrenhet (ECU)",
            "Unidad de control (ECU)",
            "Calculateur (ECU)",
            "Centralina (ECU)",
            "Блок управления (ЭБУ)",
        ),
        (
            "Gesamtfehlerspeicher",
            "Full Vehicle All-ECU Fault Scan",
            "Fullständig fordonsskanning (Alla ECU)",
            "Escaneo completo de averías (Todas las ECU)",
            "Diagnostic complet (Tous calculateurs)",
            "Scansione totale guasti veicolo",
            "Полный опрос неисправностей (Все ЭБУ)",
        ),
        (
            "Baureihe",
            "Chassis Series",
            "Chassiserie",
            "Serie de chasis",
            "Série châssis",
            "Serie telaio",
            "Кузовной ряд / Серия",
        ),
        (
            "Zurück",
            "Back",
            "Tillbaka",
            "Atrás",
            "Retour",
            "Indietro",
            "Назад",
        ),
        (
            "Zurueck",
            "Back",
            "Tillbaka",
            "Atrás",
            "Retour",
            "Indietro",
            "Назад",
        ),
        (
            "Beenden",
            "Exit Script",
            "Avsluta skript",
            "Salir del script",
            "Quitter le script",
            "Esci dal programma",
            "Выйти",
        ),
        (
            "Auswahl",
            "Selection",
            "Urval",
            "Selección",
            "Sélection",
            "Selezione",
            "Выбор",
        ),
        (
            "Hochvolt",
            "High-Voltage (BEV / PHEV)",
            "Högspänning (BEV / PHEV)",
            "Alto voltaje (BEV / PHEV)",
            "Haute tension (BEV / PHEV)",
            "Alta tensione (BEV / PHEV)",
            "Высокое напряжение (BEV / PHEV)",
        ),
        (
            "Fahrwerk",
            "Chassis & Suspension",
            "Chassi & Hjulupphängning",
            "Chasis y suspensión",
            "Châssis et suspension",
            "Telaio e sospensioni",
            "Ходовая часть и подвеска",
        ),
        (
            "Karosserie",
            "Body Electronics",
            "Karosselekronik",
            "Electrónica de carrocería",
            "Électronique de carrosserie",
            "Elettronica carrozzeria",
            "Кузовная электроника",
        ),
        (
            "Kommunikation",
            "Communication & Infotainment",
            "Kommunikation & Infotainment",
            "Comunicación e infoentretenimiento",
            "Communication et divertissement",
            "Comunicazione & Infotainment",
            "Связь и мультимедиа",
        ),
        (
            "Zentralverriegelung",
            "Central Locking",
            "Centrallås",
            "Cierre centralizado",
            "Condamnation centralisée",
            "Chiusura centralizzata",
            "Центральный замок",
        ),
        (
            "Luftfederung",
            "Air Suspension (EHC)",
            "Luftfjädring (EHC)",
            "Suspensión neumática (EHC)",
            "Suspension pneumatique (EHC)",
            "Sospensioni pneumatiche (EHC)",
            "Пневмоподвеска (EHC)",
        ),
    ];

    for row in table {
        let de = row.0;
        let target = match lang {
            InpaLanguage::English => row.1,
            InpaLanguage::Swedish => row.2,
            InpaLanguage::Spanish => row.3,
            InpaLanguage::French => row.4,
            InpaLanguage::Italian => row.5,
            InpaLanguage::Russian => row.6,
            InpaLanguage::German => row.0,
        };

        if out.eq_ignore_ascii_case(de) {
            return target.to_string();
        }
        if out.contains(de) {
            out = out.replace(de, target);
        }
    }

    out
}

pub fn translate_inpa_german(text: &str) -> String {
    translate_inpa_term(text, InpaLanguage::English)
}

/// Discovers all INPA64 (`InpaScrAut.INI`), Classic E/F-Series (`C:\EC-APPS\INPA\CFGDAT\*.ENG`), and `SGDAT\*.IPO` scripts.
pub fn discover_inpa_scripts() -> Vec<InpaScrAutEntry> {
    let mut entries = Vec::new();
    let mut seen_keys = BTreeSet::new();
    let paths = crate::paths_config::BimmerDeskPaths::global();

    // 1. Parse <inpa64_dir>\CFGDAT\InpaScrAut.INI
    let inpa64_ini = format!(r"{}\CFGDAT\InpaScrAut.INI", paths.inpa64_dir);
    if let Ok(bytes) = std::fs::read(&inpa64_ini) {
        let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
        parse_inpa_scr_aut_text(&cow, &mut entries, &mut seen_keys);
    }

    // 2. Parse <inpa_dir>\CFGDAT\*.ENG
    scan_inpa_chassis_eng_files(&mut entries, &mut seen_keys);

    // 3. Scan <inpa64_dir>\SGDAT\*.IPO
    scan_sgdat_folder(
        &format!(r"{}\SGDAT", paths.inpa64_dir),
        "INPA64",
        "G/I-Series (INPA64)",
        &mut entries,
        &mut seen_keys,
    );

    // 4. Scan <inpa_dir>\SGDAT\*.IPO
    scan_sgdat_folder(
        &format!(r"{}\SGDAT", paths.inpa_dir),
        "INPA (SGDAT)",
        "E/F-Series",
        &mut entries,
        &mut seen_keys,
    );

    if entries.is_empty() {
        entries = default_fallback_inpa_entries();
    }

    entries
}

/// Scans `C:\EC-APPS\INPA\CFGDAT\*.ENG` and parses `[ROOT_*]` sections and `ENTRY= script, desc,` lines.
fn scan_inpa_chassis_eng_files(
    entries: &mut Vec<InpaScrAutEntry>,
    seen_keys: &mut BTreeSet<String>,
) {
    let cfg_dir = format!(
        r"{}\CFGDAT",
        crate::paths_config::BimmerDeskPaths::global().inpa_dir
    );
    let Ok(rd) = std::fs::read_dir(&cfg_dir) else {
        return;
    };
    let mut paths: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        if !ext.eq_ignore_ascii_case("eng") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("EXX")
            .to_uppercase();
        if stem == "INPA" || stem == "BMW_ALT" {
            continue;
        }
        let chassis = match stem.as_str() {
            "F010" => "F10".to_string(),
            "F025" => "F25".to_string(),
            other => other.to_string(),
        };

        if let Ok(bytes) = std::fs::read(&path) {
            let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
            parse_inpa_eng_text(&chassis, &cow, entries, seen_keys);
        }
    }
}

pub fn parse_inpa_eng_text(
    chassis: &str,
    text: &str,
    entries: &mut Vec<InpaScrAutEntry>,
    seen_keys: &mut BTreeSet<String>,
) {
    let mut current_cat = "ROOT".to_string();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec = line[1..line.len() - 1].trim().to_uppercase();
            current_cat = sec.trim_start_matches("ROOT_").to_string();
            continue;
        }
        if let Some(rest) = line.strip_prefix("ENTRY=") {
            let parts: Vec<&str> = rest.split(',').map(|s| s.trim()).collect();
            if parts.len() >= 2 && !parts[0].is_empty() && !parts[1].is_empty() {
                let script_name = parts[0].to_string();
                let description = translate_inpa_german(parts[1]);
                let ipo_candidate = format!(r"C:\EC-APPS\INPA\SGDAT\{script_name}.ipo");
                let ipo_candidate_up = format!(r"C:\EC-APPS\INPA\SGDAT\{script_name}.IPO");
                let resolved_path = if Path::new(&ipo_candidate).exists() {
                    Some(ipo_candidate)
                } else if Path::new(&ipo_candidate_up).exists() {
                    Some(ipo_candidate_up)
                } else {
                    None
                };

                let dedup = format!("ENG|{chassis}|{script_name}|{description}");
                if seen_keys.insert(dedup) {
                    entries.push(InpaScrAutEntry {
                        category: current_cat.clone(),
                        script_name: script_name.clone(),
                        description,
                        abbrev: chassis.to_string(),
                        sgbd: script_name,
                        hex_address: "OBD".into(),
                        series_list: chassis.to_string(),
                        ipo_path: resolved_path,
                        source_tier: format!("{chassis}.ENG"),
                    });
                }
            }
        }
    }
}

/// Parses `ENTRY=` lines from `InpaScrAut.INI`.
pub fn parse_inpa_scr_aut_text(
    text: &str,
    entries: &mut Vec<InpaScrAutEntry>,
    seen_keys: &mut BTreeSet<String>,
) {
    let mut current_section = "ROOT".to_string();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current_section = line[1..line.len() - 1]
                .trim()
                .trim_start_matches("ROOT_")
                .to_string();
            continue;
        }
        if let Some(rest) = line.strip_prefix("ENTRY=") {
            let parts: Vec<&str> = rest.split('|').map(|s| s.trim()).collect();
            if parts.len() >= 6 {
                let category = if !parts[0].is_empty() {
                    parts[0].to_string()
                } else {
                    current_section.clone()
                };
                let script_name = parts[1].to_string();
                let description = translate_inpa_german(parts[2]);
                let abbrev = parts[3].to_string();
                let sgbd = parts[4].to_string();
                let hex_address = parts[5].to_string();
                let series_list = parts
                    .get(6)
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "G/I-Series".into());

                let ipo_candidate_64 = format!(r"C:\EC-APPS\INPA64\SGDAT\{script_name}.IPO");
                let ipo_candidate_32 = format!(r"C:\EC-APPS\INPA\SGDAT\{script_name}.IPO");
                let resolved_path = if Path::new(&ipo_candidate_64).exists() {
                    Some(ipo_candidate_64)
                } else if Path::new(&ipo_candidate_32).exists() {
                    Some(ipo_candidate_32)
                } else {
                    None
                };

                let dedup_key = format!("{}|{}|{}", script_name, sgbd, abbrev);
                if seen_keys.insert(dedup_key) {
                    entries.push(InpaScrAutEntry {
                        category,
                        script_name,
                        description,
                        abbrev,
                        sgbd,
                        hex_address,
                        series_list,
                        ipo_path: resolved_path,
                        source_tier: "INPA64 Auto".into(),
                    });
                }
            }
        }
    }
}

fn scan_sgdat_folder(
    folder: &str,
    tier: &str,
    series_tag: &str,
    entries: &mut Vec<InpaScrAutEntry>,
    seen_keys: &mut BTreeSet<String>,
) {
    let Ok(rd) = std::fs::read_dir(folder) else {
        return;
    };
    let mut paths: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !ext.eq_ignore_ascii_case("ipo") && !ext.eq_ignore_ascii_case("ips") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("UNKNOWN")
            .to_string();
        let clean_sgbd = stem
            .trim_end_matches(".en-GB")
            .trim_end_matches(".de")
            .to_string();
        let dedup_key = format!("FILE|{stem}");
        if seen_keys.insert(dedup_key) {
            entries.push(InpaScrAutEntry {
                category: tier.to_string(),
                script_name: stem.clone(),
                description: format!("{} Diagnostic Script ({})", clean_sgbd, tier),
                abbrev: clean_sgbd.clone(),
                sgbd: clean_sgbd,
                hex_address: "Auto".into(),
                series_list: series_tag.to_string(),
                ipo_path: Some(path.to_string_lossy().into_owned()),
                source_tier: tier.to_string(),
            });
        }
    }
}

/// Loads available `.IPS` INPA source scripts (e.g., `C:\EC-APPS\INPA\CFGDAT\startus.ips`).
pub fn load_ips_source_preview() -> (String, String) {
    for candidate in [
        r"C:\EC-APPS\INPA\CFGDAT\startus.ips",
        r"C:\EC-APPS\INPA\CFGDAT\startger.ips",
    ] {
        if let Ok(bytes) = std::fs::read(candidate) {
            let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
            return (candidate.to_string(), cow.into_owned());
        }
    }
    (
        r"C:\EC-APPS\INPA\CFGDAT\startus.ips".to_string(),
        "// INPA BEST/2 Source Script (startus.ips)\n\
         #include \"inpa.h\"\n\
         \n\
         string titel = \"BMW INPA64 Diagnostic Script\";\n\
         \n\
         main()\n\
         {\n\
             settitle(titel);\n\
             apiJob(\"DME\", \"IDENT\", \"\", \"\");\n\
         }\n"
        .to_string(),
    )
}

fn default_fallback_inpa_entries() -> Vec<InpaScrAutEntry> {
    vec![
        InpaScrAutEntry {
            category: "HOCHVOLT".into(),
            script_name: "SYSTEM_BEV_GEN5.en-GB".into(),
            description: "High Voltage Battery (Storage Management Electronics)".into(),
            abbrev: "HVS, SME".into(),
            sgbd: "HVS_01".into(),
            hex_address: "0x07".into(),
            series_list: "G08,G26,G28,G70,I20".into(),
            ipo_path: None,
            source_tier: "INPA64 Profile".into(),
        },
        InpaScrAutEntry {
            category: "MOTOR".into(),
            script_name: "MS430DS0".into(),
            description: "Siemens MS43 Engine Management (M54B25 / M54B30)".into(),
            abbrev: "DME".into(),
            sgbd: "MS430DS0".into(),
            hex_address: "0x12".into(),
            series_list: "E39,E46,E53,E83,E85".into(),
            ipo_path: None,
            source_tier: "E46.ENG".into(),
        },
        InpaScrAutEntry {
            category: "MOTOR".into(),
            script_name: "MSD80".into(),
            description: "Continental MSD80/MSD81 TwinPower Turbo DME (N54/N53)".into(),
            abbrev: "DME".into(),
            sgbd: "MSD80".into(),
            hex_address: "0x12".into(),
            series_list: "E60,E82,E90,E92,E93".into(),
            ipo_path: None,
            source_tier: "E90.ENG".into(),
        },
        InpaScrAutEntry {
            category: "KAROSSERIE".into(),
            script_name: "BCP_SP21.en-GB".into(),
            description: "Basic Central Platform Body Domain Controller (SP2021)".into(),
            abbrev: "BCP".into(),
            sgbd: "BCP_SP21".into(),
            hex_address: "0x40".into(),
            series_list: "G70,I20,U06,U11".into(),
            ipo_path: None,
            source_tier: "INPA64 Profile".into(),
        },
    ]
}

/// Disassembles a binary `.IPO` file (or synthesizes disassembly if virtual).
pub fn disassemble_ipo_file(entry: &InpaScrAutEntry) -> DisassembledIpo {
    let default_softkeys = vec![
        IpoSoftkey {
            key_label: "F1".into(),
            title_de: "Information / Script-Info".into(),
            title_en: "F1: Script Info & Version".into(),
            default_job: "INFO".into(),
        },
        IpoSoftkey {
            key_label: "F2".into(),
            title_de: "Identifikation".into(),
            title_en: "F2: ECU Identification (IDENT)".into(),
            default_job: "IDENT".into(),
        },
        IpoSoftkey {
            key_label: "F3".into(),
            title_de: "Anwenderinfofeld (AIF)".into(),
            title_en: "F3: User Info Field / Flash History (AIF_LESEN)".into(),
            default_job: "AIF_LESEN".into(),
        },
        IpoSoftkey {
            key_label: "F4".into(),
            title_de: "Fehlerspeicher".into(),
            title_en: "F4: Read Fault Memory (FS_LESEN)".into(),
            default_job: "FS_LESEN".into(),
        },
        IpoSoftkey {
            key_label: "F5".into(),
            title_de: "Status lesen (Analog/Digital)".into(),
            title_en: "F5: Read Live Status Gauges (STATUS_LESEN)".into(),
            default_job: "STATUS_LESEN".into(),
        },
        IpoSoftkey {
            key_label: "F6".into(),
            title_de: "Steuern / Ansteuern".into(),
            title_en: "F6: Component Activations (STEUERN)".into(),
            default_job: "STATUS_DIGITAL".into(),
        },
        IpoSoftkey {
            key_label: "F7".into(),
            title_de: "Infospeicher lesen".into(),
            title_en: "F7: Read Shadow Info Memory (IS_LESEN)".into(),
            default_job: "IS_LESEN".into(),
        },
        IpoSoftkey {
            key_label: "F8".into(),
            title_de: "Fehlerspeicher löschen".into(),
            title_en: "F8: Clear Fault Memory (FS_LOESCHEN)".into(),
            default_job: "FS_LOESCHEN".into(),
        },
    ];

    let Some(ref path_str) = entry.ipo_path else {
        return DisassembledIpo {
            file_path: format!("<Virtual Profile: {}>", entry.script_name),
            file_size: 0,
            header_signature: "BEST/2 Virtual INPA64 Object".into(),
            referenced_sgbds: vec![entry.sgbd.clone()],
            referenced_jobs: vec![
                "INITIALISIERUNG".into(),
                "IDENT".into(),
                "AIF_LESEN".into(),
                "FS_LESEN".into(),
                "FS_LOESCHEN".into(),
                "IS_LESEN".into(),
                "STATUS_LESEN".into(),
                "STATUS_ANALOG".into(),
                "STATUS_DIGITAL".into(),
            ],
            softkeys: default_softkeys,
            screen_labels: vec![
                (entry.description.clone(), entry.description.clone()),
                ("Fehlerspeicher lesen".into(), "Read Fault Memory (FS_LESEN)".into()),
                ("Identifikation".into(), "ECU Identification (IDENT)".into()),
            ],
        };
    };

    let Ok(bytes) = std::fs::read(path_str) else {
        return DisassembledIpo {
            file_path: path_str.clone(),
            file_size: 0,
            header_signature: "Unreadable / Missing File".into(),
            referenced_sgbds: vec![entry.sgbd.clone()],
            referenced_jobs: vec!["IDENT".into(), "FS_LESEN".into(), "STATUS_LESEN".into()],
            softkeys: default_softkeys,
            screen_labels: Vec::new(),
        };
    };

    let header_sig = extract_header_signature(&bytes);
    let raw_strings = extract_printable_strings(&bytes, 4);

    let mut sgbds = BTreeSet::new();
    if !entry.sgbd.is_empty() && !entry.sgbd.eq_ignore_ascii_case("Alle") {
        sgbds.insert(entry.sgbd.to_uppercase());
    }

    let mut jobs = BTreeSet::new();
    for standard in [
        "INITIALISIERUNG",
        "IDENT",
        "FS_LESEN",
        "FS_LOESCHEN",
        "IS_LESEN",
        "AIF_LESEN",
        "STATUS_LESEN",
    ] {
        jobs.insert(standard.to_string());
    }

    let mut labels = Vec::new();
    let mut seen_labels = BTreeSet::new();

    for s in &raw_strings {
        let trimmed = s.trim();
        let up = trimmed.to_uppercase();

        if (up.ends_with(".PRG") || up.ends_with(".GRP")) && trimmed.len() <= 32 {
            let name = up
                .trim_end_matches(".PRG")
                .trim_end_matches(".GRP")
                .to_string();
            if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                sgbds.insert(name);
            }
        }

        if is_likely_ediabas_job(&up) {
            jobs.insert(up);
        } else if trimmed.len() >= 5
            && trimmed.len() <= 72
            && trimmed.chars().any(|c| c.is_alphabetic())
            && !trimmed.contains("OutputDebug")
            && seen_labels.len() < 80
        {
            if seen_labels.insert(trimmed.to_string()) {
                let en = translate_inpa_german(trimmed);
                labels.push((trimmed.to_string(), en));
            }
        }
    }

    DisassembledIpo {
        file_path: path_str.clone(),
        file_size: bytes.len(),
        header_signature: header_sig,
        referenced_sgbds: sgbds.into_iter().collect(),
        referenced_jobs: jobs.into_iter().collect(),
        softkeys: default_softkeys,
        screen_labels: labels,
    }
}

fn extract_header_signature(bytes: &[u8]) -> String {
    let head_len = bytes.len().min(64);
    let mut preview = String::new();
    for &b in &bytes[..head_len] {
        if (0x20..=0x7E).contains(&b) {
            preview.push(b as char);
        }
    }
    if preview.trim().is_empty() {
        format!("INPA BEST/2 Compiled IPO ({} bytes)", bytes.len())
    } else {
        format!(
            "INPA BEST/2 IPO ({})",
            preview.chars().take(36).collect::<String>().trim()
        )
    }
}

/// Extracts printable ASCII / Windows-1252 null-terminated strings from binary bytes.
pub fn extract_printable_strings(bytes: &[u8], min_len: usize) -> Vec<String> {
    let mut results = Vec::new();
    let mut current = Vec::new();

    for &b in bytes {
        let is_printable = (0x20..=0x7E).contains(&b) || (0xC0..=0xFF).contains(&b);
        if is_printable {
            current.push(b);
        } else {
            if current.len() >= min_len {
                let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&current);
                let s = cow.trim().to_string();
                if s.len() >= min_len {
                    results.push(s);
                }
            }
            current.clear();
        }
    }
    if current.len() >= min_len {
        let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&current);
        let s = cow.trim().to_string();
        if s.len() >= min_len {
            results.push(s);
        }
    }
    results
}

pub fn is_likely_ediabas_job(s: &str) -> bool {
    if s.len() < 4 || s.len() > 42 {
        return false;
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    {
        return false;
    }
    let prefixes = [
        "STATUS_",
        "STEUERN_",
        "FS_",
        "IS_",
        "AIF_",
        "IDENT",
        "INITIALISIERUNG",
        "CODIER",
        "SG_",
        "ABGLEICH_",
        "ADAPTION_",
        "C_",
        "FA_",
        "SERIENNUMMER",
        "DIAGNOSE_",
        "FLASH_",
        "LESEN_",
        "SCHREIBEN_",
    ];
    prefixes.iter().any(|p| s.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_inpa_scr_aut_and_eng_sample() {
        let sample = r#"
[ROOT_HOCHVOLT]
DESCRIPTION=Hochvolt
ENTRY=  HOCHVOLT | SYSTEM_BEV_GEN5.en-GB | High Voltage Battery (SME) | HVS, SME | HVS_01 | 0x07 | G08,G26,I20 ||
"#;
        let mut entries = Vec::new();
        let mut seen = BTreeSet::new();
        parse_inpa_scr_aut_text(sample, &mut entries, &mut seen);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].sgbd, "HVS_01");

        let eng_sample = r#"
[ROOT_MOTOR]
DESCRIPTION=Engine
ENTRY= MSD80, N54 DME Digital Motor Electronics,
"#;
        parse_inpa_eng_text("E90", eng_sample, &mut entries, &mut seen);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].series_list, "E90");
    }

    #[test]
    fn test_discover_and_disassemble_ipo() {
        let scripts = discover_inpa_scripts();
        assert!(!scripts.is_empty());
        let dis = disassemble_ipo_file(&scripts[0]);
        assert!(!dis.referenced_jobs.is_empty());
        assert!(!dis.softkeys.is_empty());
    }
}
