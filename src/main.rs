#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Apex EDIABAS & Script Studio v1.0.0
//!
//! Unified 64-Bit Replacement & Script Runner for INPA / INPA64 (`.IPO` / `.IPS`),
//! NCS Expert (`CABD .IPO` + `COAPI/CDH` + `FA_eng.txt`), Tool32 (`.PRG` / `.GRP` `0xF7` Disassembler),
//! and Factory EDIABAS Binaries (`bestver.exe`, `bestinfo.exe`, `traceXML.exe`, `INPACOMP.exe`),
//! powered directly by 64-bit `C:\EDIABAS\BIN\api64.dll`.

mod api64;
mod factory_tools;
mod ipo_engine;
mod ncs_cabd;
mod theme;
mod tool32_prg;

use api64::{execute_api64_job, inspect_api64_environment, Api64HealthReport, ApiJobResponse};
use eframe::egui::{self, Color32, RichText, ScrollArea, Stroke};
use factory_tools::{discover_factory_tools, launch_factory_gui_tool, run_cli_inspector, FactoryToolSpec};
use ipo_engine::{
    disassemble_ipo_file, discover_inpa_scripts, DisassembledIpo, InpaScrAutEntry,
};
use ncs_cabd::{DecodedFaToken, NcsCabdWorkspace};
use std::time::{Duration, Instant};
use theme::{
    apply_fluent_theme, defined_tab_button, fluent_card, render_m_stripe, status_badge,
    workshop_guide_banner, COLOR_ACCENT, COLOR_ACCENT_HOVER, COLOR_CARD_BORDER, COLOR_DANGER,
    COLOR_SIDEBAR, COLOR_SUCCESS, COLOR_TEXT_MUTED, COLOR_TEXT_PRIMARY, COLOR_TEXT_SECONDARY,
    COLOR_WARNING,
};
use tool32_prg::{
    disassemble_prg_binary, load_ecu_functions_xml_sample, scan_ediabas_ecu_files, DisassembledPrg,
    EcuFunctionXmlEntry, PrgFileSummary,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StudioTab {
    InpaIpoStudio,
    NcsCabdStudio,
    Tool32PrgWorkstation,
    FactoryBinaries,
    Api64Health,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NcsSubTab {
    FaDecoder,
    CabdScripts,
    CoapiReference,
}

struct ApexEdiabasStudioApp {
    active_tab: StudioTab,
    force_simulation: bool,
    status_banner: String,

    // api64.dll health & execution history
    api64_health: Api64HealthReport,
    last_response: Option<ApiJobResponse>,
    job_history: Vec<ApiJobResponse>,

    // Tab 1: INPA / INPA64 .IPO Studio
    inpa_scripts: Vec<InpaScrAutEntry>,
    inpa_search: String,
    inpa_category_filter: String,
    selected_inpa_idx: usize,
    disassembled_ipo: Option<DisassembledIpo>,
    inpa_custom_args: String,

    // Tab 2: NCS Expert CABD & FA Studio
    ncs_sub_tab: NcsSubTab,
    ncs_workspace: NcsCabdWorkspace,
    fa_input_string: String,
    decoded_fa: Vec<DecodedFaToken>,
    fa_catalog_search: String,
    selected_cabd_idx: usize,
    ncs_target_sgbd: String,
    coapi_search: String,

    // Tab 3: Tool32 64-Bit .PRG / .GRP Workstation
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
    show_ecu_functions_modal: bool,

    // Tab 4: Factory Binary Workbench
    factory_tools: Vec<FactoryToolSpec>,
    inspector_target_path: String,
    inspector_output: String,
}

impl ApexEdiabasStudioApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let api64_health = inspect_api64_environment();
        let inpa_scripts = discover_inpa_scripts();
        let disassembled_ipo = inpa_scripts.first().map(disassemble_ipo_file);

        let ncs_workspace = NcsCabdWorkspace::load();
        let default_fa = "E90_#0311&LCSW%0475*VB71$205$249$2MF$302$322$337$403$423$431$459$481$494$502$508$521$522$524$534$544$563$609$644$688$704$710$715$760$775-B090+K302".to_string();
        let decoded_fa = ncs_workspace.decode_fa_string(&default_fa);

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

        let initial_resp = execute_api64_job("DME", "IDENT", "", false);

        Self {
            active_tab: StudioTab::InpaIpoStudio,
            force_simulation: false,
            status_banner: format!(
                "Ready — Loaded {} INPA/INPA64 scripts, {} NCS FA codes, and {} ECU .PRG/.GRP files.",
                inpa_scripts.len(),
                ncs_workspace.fa_dictionary.len(),
                prg_files.len()
            ),
            api64_health,
            last_response: Some(initial_resp.clone()),
            job_history: vec![initial_resp],
            inpa_scripts,
            inpa_search: String::new(),
            inpa_category_filter: "ALL".into(),
            selected_inpa_idx: 0,
            disassembled_ipo,
            inpa_custom_args: String::new(),
            ncs_sub_tab: NcsSubTab::FaDecoder,
            ncs_workspace,
            fa_input_string: default_fa,
            decoded_fa,
            fa_catalog_search: String::new(),
            selected_cabd_idx: 0,
            ncs_target_sgbd: "CAS".into(),
            coapi_search: String::new(),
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
            show_ecu_functions_modal: false,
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

        // Keyboard shortcut F5 for single-shot execution in Tool32 tab
        if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
            if let Some(prg) = self.prg_files.get(self.selected_prg_idx).cloned() {
                let job = self.selected_job_name.clone();
                let args = self.tool32_job_args.clone();
                self.dispatch_job(&prg.stem_upper, &job, &args);
            }
        }

        // Left Avalonia Floating Dock Sidebar
        egui::SidePanel::left("avalonia_sidebar")
            .resizable(false)
            .exact_width(255.0)
            .frame(
                egui::Frame::NONE
                    .fill(COLOR_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, COLOR_CARD_BORDER))
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                render_m_stripe(ui);
                ui.add_space(8.0);
                ui.label(
                    RichText::new("⚡ APEX EDIABAS STUDIO")
                        .size(16.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new("64-Bit INPA64 • NCS CABD • Tool32")
                        .size(11.5)
                        .color(COLOR_TEXT_SECONDARY),
                );
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    if self.api64_health.api64_present {
                        status_badge(ui, "api64.dll READY", COLOR_SUCCESS);
                    } else {
                        status_badge(ui, "SIMULATION MODE", COLOR_WARNING);
                    }
                    status_badge(
                        ui,
                        &format!("{} PRGs", self.prg_files.len()),
                        COLOR_ACCENT_HOVER,
                    );
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                let nav_items = [
                    (
                        StudioTab::InpaIpoStudio,
                        "🖥  INPA / INPA64 .IPO Studio",
                    ),
                    (
                        StudioTab::NcsCabdStudio,
                        "🧬  NCS CABD & FA Decoder",
                    ),
                    (
                        StudioTab::Tool32PrgWorkstation,
                        "🛠  Tool32 64-Bit .PRG Runner",
                    ),
                    (
                        StudioTab::FactoryBinaries,
                        "🧰  Factory Binary Workbench",
                    ),
                    (
                        StudioTab::Api64Health,
                        "🛡  api64.dll FFI & Trace Log",
                    ),
                ];

                for (tab, label) in nav_items {
                    let btn = defined_tab_button(ui, self.active_tab == tab, label);
                    if btn.clicked() {
                        self.active_tab = tab;
                    }
                    ui.add_space(4.0);
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                ui.checkbox(
                    &mut self.force_simulation,
                    RichText::new("Force Offline Simulation").size(12.0),
                );
                ui.label(
                    RichText::new(format!(
                        "Interface: {}",
                        self.api64_health.interface_type
                    ))
                    .size(11.0)
                    .color(COLOR_TEXT_MUTED),
                );
                ui.label(
                    RichText::new(format!(
                        "INPA Scripts: {} | FA Codes: {}",
                        self.inpa_scripts.len(),
                        self.ncs_workspace.fa_dictionary.len()
                    ))
                    .size(11.0)
                    .color(COLOR_TEXT_MUTED),
                );
            });

        // Bottom Status Bar
        egui::TopBottomPanel::bottom("avalonia_status_bar")
            .exact_height(32.0)
            .frame(
                egui::Frame::NONE
                    .fill(COLOR_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, COLOR_CARD_BORDER))
                    .inner_margin(egui::Margin::symmetric(14, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&self.status_banner)
                            .size(11.5)
                            .color(COLOR_TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("💾 Export CSV").clicked() {
                            self.export_last_response_csv();
                        }
                        if ui.small_button("📄 Export JSON").clicked() {
                            self.export_last_response_json();
                        }
                    });
                });
            });

        // Main Central Canvas
        egui::CentralPanel::default().show(ctx, |ui| {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    match self.active_tab {
                        StudioTab::InpaIpoStudio => self.render_inpa_ipo_tab(ui),
                        StudioTab::NcsCabdStudio => self.render_ncs_cabd_tab(ui),
                        StudioTab::Tool32PrgWorkstation => self.render_tool32_prg_tab(ui),
                        StudioTab::FactoryBinaries => self.render_factory_binaries_tab(ui),
                        StudioTab::Api64Health => self.render_api64_health_tab(ui),
                    }
                    ui.add_space(12.0);
                    self.render_live_result_card(ui);
                });
        });
    }
}

impl ApexEdiabasStudioApp {
    fn render_inpa_ipo_tab(&mut self, ui: &mut egui::Ui) {
        workshop_guide_banner(
            ui,
            "🖥",
            "INPA & INPA64 .IPO Virtual Cockpit & Bytecode Disassembler",
            "Parses C:\\EC-APPS\\INPA64\\CFGDAT\\InpaScrAut.INI and SGDAT\\*.IPO scripts, disassembles embedded SGBDs & Jobs, and runs them natively over 64-bit api64.dll.",
            &[
                "Select Category or Search .IPO Script",
                "Inspect Disassembled SGBDs, Jobs & Translated Labels",
                "Click Any Virtual Softkey (F1..F8) or Extracted Job to Execute via api64.dll",
            ],
        );
        ui.add_space(10.0);

        ui.columns(2, |cols| {
            // Left column: Script Catalog
            fluent_card(&mut cols[0], |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("📂 Discovered INPA64 & INPA .IPO Scripts")
                            .size(14.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    status_badge(
                        ui,
                        &format!("{} Scripts", self.inpa_scripts.len()),
                        COLOR_ACCENT,
                    );
                });
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.label("Search:");
                    ui.text_edit_singleline(&mut self.inpa_search);
                    if ui.small_button("Clear").clicked() {
                        self.inpa_search.clear();
                    }
                });

                ui.horizontal_wrapped(|ui| {
                    for cat in [
                        "ALL",
                        "HOCHVOLT",
                        "MOTOR",
                        "GETRIEBE",
                        "FAHRWERK",
                        "KAROSSERIE",
                        "ROOT",
                    ] {
                        if ui
                            .selectable_label(self.inpa_category_filter == cat, cat)
                            .clicked()
                        {
                            self.inpa_category_filter = cat.to_string();
                        }
                    }
                });
                ui.add_space(6.0);

                let q = self.inpa_search.to_lowercase();
                let cat_filter = self.inpa_category_filter.clone();
                let mut newly_selected: Option<usize> = None;

                ScrollArea::vertical()
                    .id_salt("inpa_script_list")
                    .max_height(280.0)
                    .show(ui, |ui| {
                        for (idx, entry) in self.inpa_scripts.iter().enumerate() {
                            if cat_filter != "ALL"
                                && !entry.category.to_uppercase().contains(&cat_filter)
                            {
                                continue;
                            }
                            if !q.is_empty()
                                && !entry.script_name.to_lowercase().contains(&q)
                                && !entry.description.to_lowercase().contains(&q)
                                && !entry.sgbd.to_lowercase().contains(&q)
                                && !entry.abbrev.to_lowercase().contains(&q)
                            {
                                continue;
                            }
                            let selected = idx == self.selected_inpa_idx;
                            let label = format!(
                                "[{}] {} — {} (SGBD: {} | {})",
                                entry.abbrev,
                                entry.script_name,
                                entry.description,
                                entry.sgbd,
                                entry.hex_address
                            );
                            if ui.selectable_label(selected, label).clicked() {
                                newly_selected = Some(idx);
                            }
                        }
                    });

                if let Some(idx) = newly_selected {
                    self.selected_inpa_idx = idx;
                    if let Some(entry) = self.inpa_scripts.get(idx) {
                        self.disassembled_ipo = Some(disassemble_ipo_file(entry));
                    }
                }
            });

            // Right column: Virtual INPA Cockpit & Bytecode Disassembly
            fluent_card(&mut cols[1], |ui| {
                let Some(entry) = self.inpa_scripts.get(self.selected_inpa_idx).cloned() else {
                    return;
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("🎛 Virtual INPA Cockpit: {}", entry.script_name))
                            .size(14.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    status_badge(ui, &entry.sgbd, COLOR_SUCCESS);
                });
                ui.label(
                    RichText::new(format!(
                        "{} • Series: {} • Address: {}",
                        entry.description, entry.series_list, entry.hex_address
                    ))
                    .size(12.0)
                    .color(COLOR_TEXT_SECONDARY),
                );
                ui.add_space(6.0);

                let target_sgbd = if entry.sgbd.eq_ignore_ascii_case("Alle") || entry.sgbd.is_empty()
                {
                    "F01".to_string()
                } else {
                    entry.sgbd.clone()
                };

                let mut job_to_run: Option<String> = None;

                if let Some(ref dis) = self.disassembled_ipo {
                    ui.label(
                        RichText::new("INPA Function Softkeys (Click to Execute via api64.dll):")
                            .size(12.0)
                            .strong()
                            .color(COLOR_ACCENT_HOVER),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for sk in &dis.softkeys {
                            if ui.button(&sk.title_en).clicked() {
                                job_to_run = Some(sk.default_job.clone());
                            }
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "Disassembled .IPO Jobs ({}) & SGBDs ({:?}):",
                            dis.referenced_jobs.len(),
                            dis.referenced_sgbds
                        ))
                        .size(12.0)
                        .strong(),
                    );
                    ScrollArea::vertical()
                        .id_salt("ipo_dis_jobs")
                        .max_height(110.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for j in &dis.referenced_jobs {
                                    if ui.small_button(format!("▶ {j}")).clicked() {
                                        job_to_run = Some(j.clone());
                                    }
                                }
                            });
                        });

                    if !dis.screen_labels.is_empty() {
                        ui.add_space(4.0);
                        ui.collapsing("🌐 Extracted .IPO Screen Strings (DE -> EN)", |ui| {
                            ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                                for (de, en) in &dis.screen_labels {
                                    ui.label(
                                        RichText::new(format!("• {de}  ->  {en}"))
                                            .size(11.0)
                                            .color(COLOR_TEXT_SECONDARY),
                                    );
                                }
                            });
                        });
                    }
                }

                if let Some(job) = job_to_run {
                    let args = self.inpa_custom_args.clone();
                    self.dispatch_job(&target_sgbd, &job, &args);
                }
            });
        });
    }

    fn render_ncs_cabd_tab(&mut self, ui: &mut egui::Ui) {
        workshop_guide_banner(
            ui,
            "🧬",
            "NCS Expert CABD .IPO Engine, COAPI/CDH Kernel & FA_eng.txt Vehicle Order Decoder",
            "Decodes any BMW Vehicle Order (FA / Fahrzeugauftrag) using all 1,900+ official English options from C:\\EC-APPS\\FindECU\\FA_eng.txt and runs NCS CABD coding workflows.",
            &[
                "Decode or Search 1,900+ FA / SA / E-Wort / HO-Wort Options",
                "Inspect NCS Expert CABD .IPO Scripts (A_E65.IPO, C_C_AUF.IPO)",
                "Run FA_READ, CODIERDATEN_LESEN, or SG_CODIEREN via api64.dll",
            ],
        );
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            if defined_tab_button(
                ui,
                self.ncs_sub_tab == NcsSubTab::FaDecoder,
                "🏷 Vehicle Order (FA) Decoder (1,900+ Codes)",
            )
            .clicked()
            {
                self.ncs_sub_tab = NcsSubTab::FaDecoder;
            }
            if defined_tab_button(
                ui,
                self.ncs_sub_tab == NcsSubTab::CabdScripts,
                "📜 NCS CABD .IPO Scripts & Coding Runner",
            )
            .clicked()
            {
                self.ncs_sub_tab = NcsSubTab::CabdScripts;
            }
            if defined_tab_button(
                ui,
                self.ncs_sub_tab == NcsSubTab::CoapiReference,
                "📘 COAPI & CDH Reference (Cabi.h)",
            )
            .clicked()
            {
                self.ncs_sub_tab = NcsSubTab::CoapiReference;
            }
        });
        ui.add_space(8.0);

        match self.ncs_sub_tab {
            NcsSubTab::FaDecoder => {
                fluent_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Vehicle Order (FA / Fahrzeugauftrag) String:")
                                .size(13.5)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        if ui.button("📡 Read FA from Vehicle (FA_READ)").clicked() {
                            let sgbd = self.ncs_target_sgbd.clone();
                            self.dispatch_job(&sgbd, "FA_READ", "");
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
                        if ui.button("🔍 Decode FA String").clicked() {
                            self.decoded_fa =
                                self.ncs_workspace.decode_fa_string(&self.fa_input_string);
                        }
                    });
                    ui.add_space(4.0);
                    if ui.text_edit_singleline(&mut self.fa_input_string).changed() {
                        self.decoded_fa =
                            self.ncs_workspace.decode_fa_string(&self.fa_input_string);
                    }
                    ui.add_space(8.0);

                    ui.columns(2, |cols| {
                        cols[0].label(
                            RichText::new(format!(
                                "✅ Decoded Vehicle Order Tokens ({})",
                                self.decoded_fa.len()
                            ))
                            .strong()
                            .color(COLOR_SUCCESS),
                        );
                        ScrollArea::vertical()
                            .id_salt("decoded_fa_scroll")
                            .max_height(220.0)
                            .show(&mut cols[0], |ui| {
                                egui::Grid::new("decoded_fa_grid")
                                    .striped(true)
                                    .num_columns(3)
                                    .show(ui, |ui| {
                                        for tok in &self.decoded_fa {
                                            ui.label(
                                                RichText::new(&tok.raw_token)
                                                    .monospace()
                                                    .strong()
                                                    .color(COLOR_ACCENT_HOVER),
                                            );
                                            ui.label(
                                                RichText::new(&tok.token_type)
                                                    .size(11.0)
                                                    .color(COLOR_TEXT_SECONDARY),
                                            );
                                            ui.label(RichText::new(&tok.description_en).size(12.0));
                                            ui.end_row();
                                        }
                                    });
                            });

                        cols[1].horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "📚 FA_eng.txt Master Catalog ({} Codes):",
                                    self.ncs_workspace.fa_dictionary.len()
                                ))
                                .strong(),
                            );
                            ui.text_edit_singleline(&mut self.fa_catalog_search);
                        });
                        let fq = self.fa_catalog_search.to_lowercase();
                        let mut add_code: Option<String> = None;
                        ScrollArea::vertical()
                            .id_salt("fa_dict_scroll")
                            .max_height(220.0)
                            .show(&mut cols[1], |ui| {
                                for (code, desc) in &self.ncs_workspace.fa_dictionary {
                                    if !fq.is_empty()
                                        && !code.to_lowercase().contains(&fq)
                                        && !desc.to_lowercase().contains(&fq)
                                    {
                                        continue;
                                    }
                                    ui.horizontal(|ui| {
                                        if ui.small_button(format!("+${code}")).clicked() {
                                            add_code = Some(code.clone());
                                        }
                                        ui.label(
                                            RichText::new(format!("{code} = {desc}")).size(11.5),
                                        );
                                    });
                                }
                            });
                        if let Some(c) = add_code {
                            self.fa_input_string.push_str(&format!("${c}"));
                            self.decoded_fa =
                                self.ncs_workspace.decode_fa_string(&self.fa_input_string);
                        }
                    });
                });
            }
            NcsSubTab::CabdScripts => {
                fluent_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("📜 NCS Expert CABD .IPO Scripts (C:\\EC-APPS\\NCSEXPER\\SGDAT)")
                                .size(14.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        status_badge(
                            ui,
                            &format!(
                                "DATEN: {:?} | CFGDAT PRGs: {}",
                                self.ncs_workspace.daten_chassis_folders,
                                self.ncs_workspace.cfgdat_prg_files.len()
                            ),
                            COLOR_ACCENT,
                        );
                    });
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        for (idx, cabd) in self.ncs_workspace.cabd_scripts.iter().enumerate() {
                            if ui
                                .selectable_label(self.selected_cabd_idx == idx, &cabd.file_name)
                                .clicked()
                            {
                                self.selected_cabd_idx = idx;
                            }
                        }
                    });

                    if let Some(cabd) = self.ncs_workspace.cabd_scripts.get(self.selected_cabd_idx).cloned() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "{} ({} bytes) — {}",
                                cabd.full_path, cabd.size_bytes, cabd.role_description
                            ))
                            .color(COLOR_TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!(
                                "CDH Workflow Calls: {:?}",
                                cabd.referenced_cdh_calls
                            ))
                            .size(11.5)
                            .color(COLOR_ACCENT_HOVER),
                        );
                        ui.add_space(6.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.label("Target ECU SGBD:");
                            ui.text_edit_singleline(&mut self.ncs_target_sgbd);
                            for job in [
                                "IDENT",
                                "FA_READ",
                                "CODIERDATEN_LESEN",
                                "SG_CODIEREN",
                                "SG_RESET",
                            ] {
                                if ui.button(format!("⚡ Run {job}")).clicked() {
                                    let target = self.ncs_target_sgbd.clone();
                                    self.dispatch_job(&target, job, "");
                                }
                            }
                        });
                    }
                });
            }
            NcsSubTab::CoapiReference => {
                fluent_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("📘 Official COAPI Error Codes & CDH Functions (C:\\EC-APPS\\NFS\\SGDAT\\Cabi.h)")
                                .size(14.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.label("Filter:");
                        ui.text_edit_singleline(&mut self.coapi_search);
                    });
                    ui.add_space(6.0);

                    let cq = self.coapi_search.to_lowercase();
                    ScrollArea::vertical()
                        .id_salt("coapi_ref_scroll")
                        .max_height(240.0)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("CDH (Codierdatenhandler) Core Workflow API:")
                                    .strong()
                                    .color(COLOR_ACCENT_HOVER),
                            );
                            for cdh in &self.ncs_workspace.cdh_functions {
                                ui.label(
                                    RichText::new(format!("• {} — {}", cdh.signature, cdh.purpose_en))
                                        .size(11.5),
                                );
                            }
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!(
                                    "COAPI Error & Status Codes ({} Loaded from Cabi.h):",
                                    self.ncs_workspace.coapi_errors.len()
                                ))
                                .strong()
                                .color(COLOR_WARNING),
                            );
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

    fn render_tool32_prg_tab(&mut self, ui: &mut egui::Ui) {
        workshop_guide_banner(
            ui,
            "🛠",
            "Modern 64-Bit Tool32 .PRG / .GRP Disassembler & Live Job Workstation",
            "Decodes C:\\EDIABAS\\ECU\\*.prg & *.grp binaries with the native 0xF7 BEST/2 mask to extract every embedded Job & Result Table, and executes them over api64.dll.",
            &[
                "Filter 2,185+ .PRG / .GRP Files in C:\\EDIABAS\\ECU",
                "Inspect Extracted Jobs & Result Columns (0xF7 Decoded)",
                "Press F5 (Single-Shot) or Enable Cyclic Polling (50ms-2000ms)",
            ],
        );
        ui.add_space(10.0);

        ui.columns(2, |cols| {
            // Left column: .PRG / .GRP Browser
            fluent_card(&mut cols[0], |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("📦 C:\\EDIABAS\\ECU SGBD (.PRG) & Group (.GRP) Catalog")
                            .size(13.5)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    status_badge(
                        ui,
                        &format!("{} Files", self.prg_files.len()),
                        COLOR_ACCENT,
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Search SGBD:");
                    ui.text_edit_singleline(&mut self.prg_search);
                    if ui.small_button("🌐 18-Lang ECUFunctions XML").clicked() {
                        self.show_ecu_functions_modal = !self.show_ecu_functions_modal;
                    }
                });
                ui.add_space(4.0);

                let pq = self.prg_search.to_uppercase();
                let mut new_prg_idx: Option<usize> = None;

                ScrollArea::vertical()
                    .id_salt("tool32_prg_list")
                    .max_height(260.0)
                    .show(ui, |ui| {
                        for (idx, p) in self.prg_files.iter().enumerate() {
                            if !pq.is_empty() && !p.file_name.to_uppercase().contains(&pq) {
                                continue;
                            }
                            let label = format!(
                                "{} ({:.1} KB){}",
                                p.file_name,
                                p.size_bytes as f64 / 1024.0,
                                if p.is_group { " [GRP]" } else { "" }
                            );
                            if ui
                                .selectable_label(self.selected_prg_idx == idx, label)
                                .clicked()
                            {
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

            // Right column: Disassembled Jobs & Execution Controls
            fluent_card(&mut cols[1], |ui| {
                let Some(ref dis) = self.disassembled_prg.clone() else {
                    return;
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("🔍 {} — {}", dis.file_name, dis.ecu_title))
                            .size(14.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    status_badge(ui, &format!("Rev {}", dis.revision), COLOR_SUCCESS);
                });
                ui.label(
                    RichText::new(format!(
                        "Author: {} • Package: {} • Magic: {}",
                        dis.origin_author, dis.package_ver, dis.object_magic
                    ))
                    .size(11.5)
                    .color(COLOR_TEXT_SECONDARY),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.label("Arguments:");
                    ui.text_edit_singleline(&mut self.tool32_job_args);
                    if ui
                        .button(RichText::new("▶ Run Job (F5)").strong())
                        .clicked()
                    {
                        let sgbd = dis.file_name.clone();
                        let job = self.selected_job_name.clone();
                        let args = self.tool32_job_args.clone();
                        self.dispatch_job(&sgbd, &job, &args);
                    }
                    ui.checkbox(&mut self.cyclic_polling, "🔄 Cyclic");
                    egui::ComboBox::from_id_salt("cyclic_ms")
                        .selected_text(format!("{} ms", self.cyclic_interval_ms))
                        .show_ui(ui, |ui| {
                            for ms in [50_u64, 100, 250, 500, 1000, 2000] {
                                ui.selectable_value(
                                    &mut self.cyclic_interval_ms,
                                    ms,
                                    format!("{ms} ms"),
                                );
                            }
                        });
                });

                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "Disassembled SGBD Jobs ({}) — Click any job to execute:",
                        dis.jobs.len()
                    ))
                    .size(12.0)
                    .strong()
                    .color(COLOR_ACCENT_HOVER),
                );

                let mut clicked_job: Option<String> = None;
                ScrollArea::vertical()
                    .id_salt("tool32_jobs_scroll")
                    .max_height(155.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for j in &dis.jobs {
                                let is_sel = &self.selected_job_name == j;
                                if ui.selectable_label(is_sel, j).clicked() {
                                    clicked_job = Some(j.clone());
                                }
                            }
                        });
                    });

                if let Some(j) = clicked_job {
                    self.selected_job_name = j.clone();
                    let sgbd = dis.file_name.clone();
                    let args = self.tool32_job_args.clone();
                    self.dispatch_job(&sgbd, &j, &args);
                }
            });
        });

        if self.show_ecu_functions_modal {
            ui.add_space(8.0);
            fluent_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(
                            "🌐 C:\\EDIABAS\\ECUFunctions\\*.xml — Official 18-Language Result Dictionary",
                        )
                        .size(13.5)
                        .strong()
                        .color(Color32::WHITE),
                    );
                    if ui.small_button("✖ Close").clicked() {
                        self.show_ecu_functions_modal = false;
                    }
                });
                ScrollArea::vertical()
                    .id_salt("ecufunc_xml_scroll")
                    .max_height(140.0)
                    .show(ui, |ui| {
                        egui::Grid::new("ecufunc_xml_grid")
                            .striped(true)
                            .num_columns(5)
                            .show(ui, |ui| {
                                ui.strong("XML File");
                                ui.strong("Result Symbol");
                                ui.strong("English (Title_engb)");
                                ui.strong("German (Title_dede)");
                                ui.strong("Swedish (Title_sv)");
                                ui.end_row();
                                for item in &self.ecu_functions_xml {
                                    ui.label(&item.xml_file);
                                    ui.label(RichText::new(&item.result_name).monospace());
                                    ui.label(&item.title_engb);
                                    ui.label(&item.title_dede);
                                    ui.label(&item.title_sv);
                                    ui.end_row();
                                }
                            });
                    });
            });
        }
    }

    fn render_factory_binaries_tab(&mut self, ui: &mut egui::Ui) {
        workshop_guide_banner(
            ui,
            "🧰",
            "Factory EDIABAS & EC-APPS Binary Workbench",
            "Silently runs CLI object inspectors (bestver.exe, bestinfo.exe, traceXML.exe, INPACOMP.exe) with CREATE_NO_WINDOW and launches factory GUI utilities.",
            &[
                "Select a Target .PRG / .GRP / .IPO File",
                "Run bestver.exe, bestinfo.exe, traceXML.exe, or INPACOMP.exe in the Embedded Console",
                "Launch Standalone GUI Utilities (bestvw32.exe, xtract.exe, INPALOAD.exe, SWID_reader.exe)",
            ],
        );
        ui.add_space(10.0);

        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Target .PRG / .IPO File:").strong());
                ui.text_edit_singleline(&mut self.inspector_target_path);
                if ui.button("📂 Browse...").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("BMW BEST/2 Objects", &["prg", "grp", "ipo", "ips", "trc"])
                        .pick_file()
                    {
                        self.inspector_target_path = p.to_string_lossy().into_owned();
                    }
                }
            });
            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                for (id, label) in [
                    ("bestver", "🔍 Run bestver.exe (Version & Header)"),
                    ("bestinfo", "📋 Run bestinfo.exe (Full Job & Symbol Dump)"),
                    ("tracexml", "📄 Run traceXML.exe (Trace XML Formatter)"),
                    ("inpacomp", "⚙ Run INPACOMP.exe (Bytecode Verification)"),
                ] {
                    if ui.button(label).clicked() {
                        self.inspector_output =
                            run_cli_inspector(id, &self.inspector_target_path);
                    }
                }
            });

            ui.add_space(6.0);
            ScrollArea::vertical()
                .id_salt("cli_inspector_out")
                .max_height(180.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.inspector_output)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .desired_rows(8),
                    );
                });
        });

        ui.add_space(10.0);
        fluent_card(ui, |ui| {
            ui.label(
                RichText::new("🚀 One-Click Factory GUI Utilities (C:\\EDIABAS\\BIN & C:\\EC-APPS)")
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
    }

    fn render_api64_health_tab(&mut self, ui: &mut egui::Ui) {
        workshop_guide_banner(
            ui,
            "🛡",
            "64-Bit C:\\EDIABAS\\BIN\\api64.dll FFI Linker & Companion DLL Health",
            "Verifies that api64.dll and all companion 64-bit runtime libraries (ebas64.dll, tracex64.dll, vmc64.dll, XEnet64.dll, XStd64.dll) resolve cleanly via LoadLibraryExW(LOAD_WITH_ALTERED_SEARCH_PATH).",
            &[
                "Verify 64-Bit DLL Presence in C:\\EDIABAS\\BIN",
                "Inspect Active Interface in EDIABAS.INI",
                "Review Full Session api64.dll Execution Audit Log",
            ],
        );
        ui.add_space(10.0);

        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("64-Bit EDIABAS Runtime DLLs (C:\\EDIABAS\\BIN)")
                        .size(14.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                if ui.button("🔄 Re-Scan Environment").clicked() {
                    self.api64_health = inspect_api64_environment();
                }
            });
            ui.add_space(6.0);

            egui::Grid::new("api64_dll_grid")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    ui.strong("DLL Name");
                    ui.strong("Status");
                    ui.strong("Size");
                    ui.strong("Architecture Role");
                    ui.end_row();
                    for dll in &self.api64_health.companion_dlls {
                        ui.label(RichText::new(&dll.name).monospace().strong());
                        if dll.present {
                            status_badge(ui, "LOADED / READY", COLOR_SUCCESS);
                        } else {
                            status_badge(ui, "SIMULATED FALLBACK", COLOR_WARNING);
                        }
                        ui.label(format!("{:.1} KB", dll.size_bytes as f64 / 1024.0));
                        ui.label(&dll.role);
                        ui.end_row();
                    }
                });
        });
    }

    fn render_live_result_card(&mut self, ui: &mut egui::Ui) {
        let Some(ref resp) = self.last_response else {
            return;
        };
        fluent_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "📊 Live api64.dll Result Table — {} :: {}",
                        resp.sgbd, resp.job
                    ))
                    .size(14.0)
                    .strong()
                    .color(Color32::WHITE),
                );
                if resp.status == "OKAY" {
                    status_badge(ui, "JOB_STATUS = OKAY", COLOR_SUCCESS);
                } else {
                    status_badge(ui, &resp.status, COLOR_DANGER);
                }
                if resp.simulated {
                    status_badge(ui, "OFFLINE SIMULATION", COLOR_WARNING);
                } else {
                    status_badge(ui, "HARDWARE API64.DLL", COLOR_ACCENT);
                }
                ui.label(
                    RichText::new(format!(
                        "{} ms • TX: {} • RX: {}",
                        resp.duration_ms, resp.raw_tx_hex, resp.raw_rx_hex
                    ))
                    .size(11.0)
                    .monospace()
                    .color(COLOR_TEXT_SECONDARY),
                );
            });
            ui.add_space(6.0);

            ScrollArea::vertical()
                .id_salt("live_result_table_scroll")
                .max_height(210.0)
                .show(ui, |ui| {
                    egui::Grid::new("live_api64_result_grid")
                        .striped(true)
                        .num_columns(5)
                        .min_col_width(80.0)
                        .show(ui, |ui| {
                            ui.strong("Set #");
                            ui.strong("Result Key");
                            ui.strong("English Description");
                            ui.strong("Value");
                            ui.strong("Unit");
                            ui.end_row();

                            for f in &resp.fields {
                                ui.label(format!("Set {}.{}", f.set_index, f.field_index));
                                ui.label(
                                    RichText::new(&f.name)
                                        .monospace()
                                        .strong()
                                        .color(COLOR_ACCENT_HOVER),
                                );
                                ui.label(
                                    RichText::new(&f.english_label)
                                        .color(COLOR_TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(&f.value)
                                        .monospace()
                                        .strong()
                                        .color(Color32::WHITE),
                                );
                                ui.label(&f.unit);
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
            .with_title("Apex EDIABAS & Script Studio v1.0.0 — 64-Bit INPA64 • NCS CABD • Tool32 (api64.dll)")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1024.0, 680.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Apex EDIABAS & Script Studio v1.0.0",
        options,
        Box::new(|cc| Ok(Box::new(ApexEdiabasStudioApp::new(cc)))),
    )
}
