# ⚡ Apex EDIABAS & Script Studio v1.0.0

**Unified 64-Bit Replacement & Script Runner for INPA / INPA64 (`.IPO` / `.IPS`), NCS Expert (`CABD .IPO` + `COAPI/CDH` + `FA_eng.txt`), Tool32 (`.PRG` / `.GRP` `0xF7` Disassembler), and Factory EDIABAS Binaries (`bestver.exe`, `bestinfo.exe`, `traceXML.exe`, `INPACOMP.exe`), powered directly by 64-bit `C:\EDIABAS\BIN\api64.dll`.**

---

## 🏗️ Architecture & Key Modules

1. **[`src/theme.rs`](src/theme.rs) — Avalonia UI (SukiUI / Semi Dark) Design System**:
   - Deep Indigo-Charcoal Base Canvas (`#11131A`), Floating Dock Sidebar (`#161922`), Elevated Specular Cards (`#1B202C` with `#2B3245` 1px borders and 10px corner radius), and Electric Azure-Indigo Accent (`#4F8EF7`).
   - Native Windows typography (`segoeui.ttf`, `seguisym.ttf`, `seguiemj.ttf`) with zero missing glyphs.

2. **[`src/api64.rs`](src/api64.rs) — Native 64-Bit `C:\EDIABAS\BIN\api64.dll` FFI Engine**:
   - Dynamically loads `C:\EDIABAS\BIN\api64.dll` via `LoadLibraryExW(..., LOAD_WITH_ALTERED_SEARCH_PATH)` and `SetDllDirectoryW` so `ebas64.dll`, `tracex64.dll`, `vmc64.dll`, `XEnet64.dll`, and `XStd64.dll` resolve cleanly.
   - Full `extern "system"` C-ABI bindings (`apiInit`, `apiEnd`, `apiJob`, `apiState`, `apiResultSets`, `apiResultNumber`, `apiResultName`, `apiResultText`, `apiResultVar`, `apiErrorCode`, `apiErrorText`).
   - Automatic offline simulation fallback when no vehicle/interface is connected.

3. **[`src/ipo_engine.rs`](src/ipo_engine.rs) — INPA & INPA64 `.IPO` / `.IPS` Parser, Auto-Discovery & Virtual Cockpit**:
   - Parses `C:\EC-APPS\INPA64\CFGDAT\InpaScrAut.INI` (Windows-1252) and scans `C:\EC-APPS\INPA64\SGDAT\*.IPO` and `C:\EC-APPS\INPA\SGDAT\*.IPO`.
   - Disassembles `.IPO` bytecode to extract referenced SGBD `.PRG` files, EDIABAS Jobs, and Virtual INPA Softkeys (`F1`..`F8`) with built-in German-to-English automotive translation.

4. **[`src/ncs_cabd.rs`](src/ncs_cabd.rs) — NCS Expert `CABD .IPO` & `COAPI / CDH` Engine + `FA_eng.txt` Decoder**:
   - Scans `C:\EC-APPS\NCSEXPER\SGDAT\*.IPO`, `CFGDAT\*.PRG`, and `DATEN\*`.
   - Parses `C:\EC-APPS\FindECU\FA_eng.txt` (Windows-1252) for all 1,900+ official English Vehicle Order (`FA` / `SA` / `E-Wort` / `HO-Wort`) descriptions.
   - Parses `C:\EC-APPS\NFS\SGDAT\Cabi.h` for official `COAPI` error codes (`1000..2499`) and `CDH*` (*Codierdatenhandler*) workflow APIs.

5. **[`src/tool32_prg.rs`](src/tool32_prg.rs) — Modern 64-Bit Tool32 `.PRG` / `.GRP` Live Disassembler & Workstation**:
   - Scans all 2,185+ `.PRG` and `.GRP` files in `C:\EDIABAS\ECU`.
   - Decodes `@EDIABAS OBJECT` binaries using the native `0xF7` XOR BEST/2 mask to extract ECU title, author, revision, exported jobs, and result columns in `<5ms`.
   - Parses `C:\EDIABAS\ECUFunctions\*.xml` for official 18-language result translations (`Title_engb`, `Title_dede`, `Title_sv`).
   - Supports Single-Shot (`F5`), Cyclic Polling (`50ms`–`2000ms`), and JSON/CSV export.

6. **[`src/factory_tools.rs`](src/factory_tools.rs) — Factory EDIABAS & EC-APPS Binary Workbench**:
   - Silent non-blocking CLI inspection (`bestver.exe`, `bestinfo.exe`, `traceXML.exe`, `INPACOMP.exe`) and one-click GUI launchers (`bestvw32.exe`, `xtract.exe`, `INPALOAD.exe`, `KVP_Edit.exe`, `RemoteEnet.exe`, `SWID_reader.exe`, `CIC.exe`, `NBT.exe`).

---

## 🚀 Quick Start

Double-click [`launch_ediabas_studio.bat`](launch_ediabas_studio.bat) or run:

```powershell
.\apex-ediabas-studio.exe
```
