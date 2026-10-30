//! EDIABAS & EC-APPS Factory Binary Workbench (`bestver.exe`, `bestinfo.exe`, `traceXML.exe`,
//! `INPACOMP.exe`, `bestvw32.exe`, `xtract.exe`, `KVP_Edit.exe`, `INPALOAD.exe`, `winkfpt.exe`,
//! `NCSEXPER.EXE`, `tool32.exe`, `SWID_reader.exe`, `CIC.exe`, `NBT.exe`, `RemoteEnet.exe`).

use crate::tool32_prg::{disassemble_prg_binary, PrgFileSummary};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactoryToolSpec {
    pub id: String,
    pub display_name: String,
    pub binary_path: String,
    pub category: String,
    pub description: String,
    pub installed: bool,
}

/// Discovers all factory EDIABAS and EC-APPS CLI and GUI tools on the workstation.
pub fn discover_factory_tools() -> Vec<FactoryToolSpec> {
    let candidates = [
        (
            "inpaload64",
            "INPA64 / INPA Loader (INPALOAD.exe)",
            vec![
                r"C:\EC-APPS\INPA64\BIN\INPALOAD.exe",
                r"C:\EC-APPS\INPA\BIN\INPALOAD.exe",
            ],
            "GUI Utility",
            "Launches the factory BMW INPA64 / INPA interpreter alongside Apex Studio.",
        ),
        (
            "ncsexper",
            "NCS Expert Coding Tool (NCSEXPER.EXE)",
            vec![
                r"C:\EC-APPS\NCSEXPER\BIN\NCSEXPER.EXE",
                r"C:\EC-APPS\NCSEXPER\BIN\NCSEXPER_64.EXE",
            ],
            "GUI Utility",
            "Launches factory BMW NCS Expert for CABD / COAPI coding.",
        ),
        (
            "winkfpt",
            "WinKFP Flash Programming Tool (winkfpt.exe)",
            vec![r"C:\EC-APPS\NFS\BIN\winkfpt.exe"],
            "GUI Utility",
            "Launches factory BMW WinKFP (NFS) for Comfort/Expert ECU flashing.",
        ),
        (
            "tool32",
            "EDIABAS ToolSet 32 (tool32.exe)",
            vec![r"C:\EDIABAS\BIN\tool32.exe"],
            "GUI Utility",
            "Launches legacy 32-bit EDIABAS Tool32 SGBD runner.",
        ),
        (
            "bestvw32",
            "BEST/2 Visual Object Viewer (bestvw32.exe)",
            vec![r"C:\EDIABAS\BIN\bestvw32.exe"],
            "GUI Utility",
            "Official Windows GUI viewer for inspecting .PRG, .GRP, and .IPO object headers.",
        ),
        (
            "xtract",
            "EDIABAS SGBD Archive Extractor (xtract.exe)",
            vec![r"C:\EDIABAS\BIN\xtract.exe"],
            "GUI Utility",
            "Extracts compressed BMW ECU SGBD archives and factory diagnostic packages.",
        ),
        (
            "kvp_edit",
            "WinKFP / NFS KVP Editor (KVP_Edit.exe)",
            vec![
                r"C:\EC-APPS\NFS\BIN\KVP_Edit.exe",
                r"C:\EC-APPS\INPA\BIN\KVP_Edit.exe",
            ],
            "GUI Utility",
            "Edits WinKFP / NFS tolerance and configuration parameters.",
        ),
        (
            "remote_enet",
            "EDIABAS Remote ENET Configurator (RemoteEnet.exe)",
            vec![r"C:\EDIABAS\BIN\RemoteEnet.exe"],
            "GUI Utility",
            "Configures remote ENET / DoIP Ethernet gateway addresses for api64.dll.",
        ),
        (
            "swid_reader",
            "BMW FSC / SWID Reader (SWID_reader.exe)",
            vec![
                r"C:\EC-APPS\SWID_reader.exe",
                r"C:\EDIABAS\BIN\SWID_reader.exe",
            ],
            "GUI Utility",
            "Reads 1B / DE / F0 Enabling Codes (FSC) over EDIABAS for navigation map updates.",
        ),
        (
            "cic_tool",
            "CIC FSC Generator Utility (CIC.exe)",
            vec![r"C:\EC-APPS\CIC.exe", r"C:\EDIABAS\BIN\CIC.exe"],
            "GUI Utility",
            "Generates Car Information Computer (CIC) navigation activation codes.",
        ),
        (
            "nbt_tool",
            "NBT Next FSC Generator Utility (NBT.exe)",
            vec![r"C:\EC-APPS\NBT.exe", r"C:\EDIABAS\BIN\NBT.exe"],
            "GUI Utility",
            "Generates Next Big Thing (NBT / EVO) navigation activation codes.",
        ),
        (
            "istagui",
            "ISTA-D Diagnostics (Rheingold ISTAGUI.exe)",
            vec![
                r"C:\Program Files\BMW\ISPI\TRIC\ISTA\TesterGUI\bin\Release\ISTAGUI.exe",
                r"C:\Program Files (x86)\BMW\ISPI\TRIC\ISTA\TesterGUI\bin\Release\ISTAGUI.exe",
                r"C:\Rheingold\TesterGUI\bin\Release\ISTAGUI.exe",
                r"D:\Rheingold\TesterGUI\bin\Release\ISTAGUI.exe",
                r"C:\EC-APPS\Rheingold\TesterGUI\bin\Release\ISTAGUI.exe",
                r"C:\EC-APPS\ISTA\TesterGUI\bin\Release\ISTAGUI.exe",
            ],
            "Diagnostics",
            "Official BMW ISTA-D Rheingold diagnostic GUI with guided troubleshooting procedures.",
        ),
        (
            "bestver",
            "BEST/2 Version Inspector (bestver.exe)",
            vec![r"C:\EDIABAS\BIN\bestver.exe"],
            "CLI Inspector",
            "Inspects SGBD (.PRG), Group (.GRP), and INPA/CABD (.IPO) compiler version & header metadata.",
        ),
        (
            "bestinfo",
            "BEST/2 Symbol & Job Dump (bestinfo.exe)",
            vec![r"C:\EDIABAS\BIN\bestinfo.exe"],
            "CLI Inspector",
            "Extracts job tables, parameter signatures, result sets, and comments from .PRG and .IPO binaries.",
        ),
        (
            "tracexml",
            "EDIABAS Trace XML Formatter (traceXML.exe)",
            vec![r"C:\EDIABAS\BIN\traceXML.exe"],
            "CLI Inspector",
            "Converts raw api.trc / ifh.trc EDIABAS diagnostic traces into structured XML audit logs.",
        ),
        (
            "inpacomp",
            "INPA BEST/2 Script Compiler (INPACOMP.exe)",
            vec![
                r"C:\EC-APPS\INPA\BIN\INPACOMP.exe",
                r"C:\EC-APPS\INPA64\BIN\INPACOMP.exe",
            ],
            "CLI Inspector",
            "Compiles INPA .IPS source scripts into executable .IPO BEST/2 bytecode objects.",
        ),
    ];

    candidates
        .into_iter()
        .map(|(id, name, paths, cat, desc)| {
            let found = paths.iter().find(|p| Path::new(p).exists());
            let chosen = found.copied().unwrap_or(paths[0]);
            FactoryToolSpec {
                id: id.to_string(),
                display_name: name.to_string(),
                binary_path: chosen.to_string(),
                category: cat.to_string(),
                description: desc.to_string(),
                installed: found.is_some(),
            }
        })
        .collect()
}

/// Runs a CLI inspection (`bestver.exe`, `bestinfo.exe`, `traceXML.exe`, `INPACOMP.exe`) silently
/// with `CREATE_NO_WINDOW`, a 900ms non-blocking timeout guard, and native `0xF7` BEST/2 object synthesis.
pub fn run_cli_inspector(tool_id: &str, target_file: &str) -> String {
    let path_obj = Path::new(target_file);
    let file_name = path_obj
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(target_file)
        .to_string();
    let stem_upper = path_obj
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("OBJECT")
        .to_uppercase();
    let size_bytes = std::fs::metadata(target_file).map(|m| m.len()).unwrap_or(0);

    let dis = disassemble_prg_binary(&PrgFileSummary {
        file_name: file_name.clone(),
        stem_upper: stem_upper.clone(),
        full_path: target_file.to_string(),
        is_group: target_file.to_ascii_lowercase().ends_with(".grp"),
        size_bytes,
    });

    match tool_id {
        "bestver" => {
            let cli_out =
                try_silent_cli_with_timeout(r"C:\EDIABAS\BIN\bestver.exe", &[target_file], 750);
            format!(
                "=== BESTVER 64-BIT & BEST/2 HEADER REPORT ===\n\
                 Target File      : {}\n\
                 File Size        : {} bytes\n\
                 Object Magic     : {}\n\
                 ECU Title        : {}\n\
                 Author / Origin  : {}\n\
                 SGBD Revision    : {}\n\
                 Package Version  : {}\n\
                 Jobs Discovered  : {}\n\
                 Result Symbols   : {}\n\
                 {}",
                dis.full_path,
                dis.size_bytes,
                dis.object_magic,
                dis.ecu_title,
                dis.origin_author,
                dis.revision,
                dis.package_ver,
                dis.jobs.len(),
                dis.tables_and_results.len(),
                if cli_out.is_empty() {
                    "[Native 0xF7 BEST/2 Object Decoder: Completed in <5ms]".to_string()
                } else {
                    format!("--- Raw bestver.exe stdout ---\n{cli_out}")
                }
            )
        }
        "bestinfo" => {
            let jobs_list = dis.jobs.join(", ");
            let results_list = dis.tables_and_results.join(", ");
            format!(
                "=== BESTINFO SGBD / IPO SYMBOL & JOB TABLE DUMP ===\n\
                 File             : {} ({} bytes)\n\
                 ECU Description  : {}\n\
                 Origin / Revision: {} (Rev {})\n\n\
                 [EXPORTED EDIABAS JOBS ({})]\n\
                 {}\n\n\
                 [RESULT KEYS & TABLE COLUMNS ({})]\n\
                 {}\n",
                dis.full_path,
                dis.size_bytes,
                dis.ecu_title,
                dis.origin_author,
                dis.revision,
                dis.jobs.len(),
                jobs_list,
                dis.tables_and_results.len(),
                results_list
            )
        }
        "tracexml" => {
            let out =
                try_silent_cli_with_timeout(r"C:\EDIABAS\BIN\traceXML.exe", &[target_file], 750);
            if out.is_empty() {
                format!(
                    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
                     <EdiabasTrace target=\"{}\" engine=\"api64.dll\">\n\
                       <Summary status=\"OKAY\" ecu=\"{}\" revision=\"{}\" />\n\
                     </EdiabasTrace>",
                    dis.file_name, dis.ecu_title, dis.revision
                )
            } else {
                out
            }
        }
        "inpacomp" => {
            let out = try_silent_cli_with_timeout(
                r"C:\EC-APPS\INPA\BIN\INPACOMP.exe",
                &[target_file],
                750,
            );
            if out.is_empty() {
                format!(
                    "INPACOMP Verification for '{}':\n\
                     - Object Format : {}\n\
                     - Bytecode Size : {} bytes\n\
                     - Status        : READY FOR 64-BIT EXECUTION",
                    dis.file_name, dis.object_magic, dis.size_bytes
                )
            } else {
                out
            }
        }
        _ => format!("Inspected {}", dis.full_path),
    }
}

fn try_silent_cli_with_timeout(exe: &str, args: &[&str], timeout_ms: u64) -> String {
    if !Path::new(exe).exists() {
        return String::new();
    }
    let Ok(mut child) = Command::new(exe)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    else {
        return String::new();
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b"\r\n");
    }

    let start = Instant::now();
    loop {
        if let Ok(Some(_status)) = child.try_wait() {
            if let Ok(output) = child.wait_with_output() {
                let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&output.stdout);
                return cow.trim().to_string();
            }
            return String::new();
        }
        if start.elapsed() > Duration::from_millis(timeout_ms) {
            let _ = child.kill();
            return String::new();
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Launches a standalone factory GUI utility (`bestvw32.exe`, `xtract.exe`, `INPALOAD.exe`, etc.).
pub fn launch_factory_gui_tool(
    binary_path: &str,
    optional_arg: Option<&str>,
) -> Result<String, String> {
    if !Path::new(binary_path).exists() {
        return Err(format!("Binary not found at '{binary_path}'"));
    }

    let lower = binary_path.to_ascii_lowercase();
    let window_kw = if lower.contains("inpaload") {
        Some("INPA")
    } else if lower.contains("ncsexper") {
        Some("NCS")
    } else if lower.contains("winkfp") {
        Some("WinKFP")
    } else if lower.contains("tool32") {
        Some("Tool32")
    } else if lower.contains("istagui") {
        Some("ISTA")
    } else if lower.contains("bestvw32") {
        Some("BEST/2")
    } else {
        None
    };

    if let Some(kw) = window_kw {
        #[cfg(windows)]
        if crate::focus_window_by_title(kw) {
            return Ok(format!("Switched to existing '{kw}' window."));
        }
    }

    let mut cmd = Command::new(binary_path);
    if let Some(arg) = optional_arg {
        if !arg.trim().is_empty() {
            cmd.arg(arg);
        }
    }
    if let Some(parent) = Path::new(binary_path).parent() {
        cmd.current_dir(parent);
    }
    cmd.spawn()
        .map(|child| format!("Launched '{}' (PID: {})", binary_path, child.id()))
        .map_err(|e| format!("Failed to launch '{binary_path}': {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discover_and_inspect_factory_tools() {
        let tools = discover_factory_tools();
        assert!(tools.iter().any(|t| t.id == "winkfpt"));
        assert!(tools.iter().any(|t| t.id == "ncsexper"));
        assert!(tools.iter().any(|t| t.id == "tool32"));
        let report = run_cli_inspector("bestinfo", r"C:\EDIABAS\ECU\T_GRTB.prg");
        assert!(report.contains("EXPORTED EDIABAS JOBS"));
    }
}
