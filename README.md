# BimmerDesk 64 v2.1 — Professional BMW Workshop Desk

> **CipherBlaze — Vibecode & Heavy Thinking Project** — Standalone 64-bit native BMW workshop desk (Slint Retained-Mode GUI) powered by `C:\EDIABAS\BIN\api64.dll` — engineered as a fast, modern replacement for INPA, NCS Expert, WinKFP, and Tool32 across E36 through F-series.

☕ **Support on Ko-fi:** [https://ko-fi.com/F0T028FQJQ](https://ko-fi.com/F0T028FQJQ)

> [!IMPORTANT]
> **No BMW Factory Software Included:** `BimmerDesk-Setup.exe` does **not** include BMW's proprietary programs or databases (`EDIABAS`, `INPA`, `NCS Expert`, `WinKFP`, `Tool32`, `ISTA`). You must source them yourself.
> **💡 Tip:** The newest `EDIABAS` files are typically included inside **ISTA-D** packages online.

---

## Key Features

- **Dynamic Multi-Series & Protocol Routing**:
  - **E36, E38, E39, E46, E53, E60, E70, E90**: `K+DCAN OBD` (`STD:OBD` / `DS2`) with chassis-specific ECU module catalogs.
  - **F10, F30, F15**: `ENET / DoIP UDS` (`TCP/UDP 6801`) with `FEM_BODY`, `BDC_BODY`, `ZGW`, `CAS4`, `HU_NBT`, `ICM_QL`, `ACSM4`.
  - **All Series**: Universal catalog of all core BMW electronic module families.
- **INPA Diagnostics & 20Hz Live Gauges**:
  - Live `KL30` battery voltage & `KL15` ignition telemetry.
  - Direct job execution (`FS_LESEN`, `FS_LOESCHEN`, `STATUS_LESEN`, `STATUS_DIGITAL`, `IDENT`, `INFO`, `CODIERDATEN_LESEN`, `ADAPTION_LOESCHEN`).
  - Offline simulation mode when no vehicle/interface is connected.
- **NCS Expert Visual Coding & FA Decoder**:
  - Interactive parameter toggle cards with plain-English descriptions and 1-click writing to `FSW_PSW.MAN`.
  - Vehicle Order (`FA`) token decoder.
- **WinKFP Comfort Updates (`.HIS` Resolver)**:
  - Enter any 7-digit ZB number to trace `.HIS` update chains and identify `.0PA` / `.0DA` firmware files.
- **Tool32 & BMW Factory Tools Launcher**:
  - Direct `.PRG` / SGBD job runner with formatted output, plus 1-click launchers for `INPA / INPA64`, `NCS Expert`, `WinKFP`, `Tool32`, `ISTA`, and `RemoteEnet`.
- **Standalone Setup Wizard (`BimmerDesk-Setup.exe`)**:
  - Auto-detects and verifies `EDIABAS`, `INPA`, `INPA64`, `NCS Expert`, `WinKFP`, and `ISTA` folders, installs `BimmerDesk.exe`, and creates Desktop/Start Menu shortcuts.

---

## Building from Source

```powershell
cd C:\Users\Diagnos\Documents\GitHub\BimmerDesk64

# Run unit tests
cargo test -- --nocapture

# Build static-linked release binaries (zero external MinGW/LLVM DLL dependencies)
cargo build --release

# Deploy to C:\EC-APPS\Utils\BimmerDesk64
Copy-Item "target\release\BimmerDesk.exe", "target\release\BimmerDesk-Setup.exe" "C:\EC-APPS\Utils\BimmerDesk64\" -Force
```

---
?? **Release Downloads:** Download BimmerDesk-Setup.exe from Releases: https://github.com/Apex-diagnostics-and-software-suite/BimmerDesk64/releases

