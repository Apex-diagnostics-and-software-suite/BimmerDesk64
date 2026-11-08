---
name: bimmerdesk
description: >-
  Comprehensive guide and workflow runbook for BimmerDesk 64 v2.0 — the professional 64-bit
  native standalone workshop desk for BMW diagnostics, live gauges, NCS coding, WinKFP updates,
  and direct Tool32 PRG execution across all BMW series (E36 through F-series).
---

# BimmerDesk 64 v2.0 — Standalone Workshop Desk Guide

This skill provides operational and development instructions for **BimmerDesk 64 v2.0**, the modern standalone 64-bit native workshop desk engineered as a direct replacement for INPA, NCS Expert, WinKFP, and Tool32.

---

## 1. Overview & Scope

`BimmerDesk.exe` is deployed to:
`C:\EC-APPS\Utils\BimmerDesk64\BimmerDesk.exe`

Unlike specialized developer/engineering tools, BimmerDesk is designed as the daily workshop driver for diagnostics, live telemetry, and direct module coding with integrated 64-bit `api64.dll` FFI.

### Core Tabs & Features

1. **Home (Workshop Overview)**:
   * Vehicle overview, live battery voltage (KL30), ignition status (KL15).
   * Direct launch/focus triggers for classic factory tools if needed.
2. **INPA Diagnostics & Live Gauges**:
   * Dynamic Control Module dropdown (`ncs_cabd::get_chassis_modules`).
   * Diagnostic job selector (`FS_LESEN`, `FS_LOESCHEN`, `STATUS_LESEN`, `STATUS_DIGITAL`, `IDENT`, `INFO`).
   * 20Hz live telemetry gauges (Speed, RPM, Coolant, Throttle, Brake, Battery).
3. **NCS Expert Visual Coding**:
   * Module parameter inspection and toggle cards (e.g. DRL, Digital Speedo).
   * 1-click writing to `C:\NCSEXPER\WORK\FSW_PSW.MAN`.
   * Vehicle Order (FA / VO) decoding.
4. **WinKFP Comfort Updates**:
   * ZB-number lookup and resolution of `.HIS` historical update chains.
   * Flash file identification (`.0PA` / `.0DA`).
5. **Tool32 & Factory Tools**:
   * Raw SGBD (`.PRG`) job runner with formatted tabular output.
   * Direct execution of live EDIABAS commands.

---

## 2. Dynamic Series & Protocol Routing

Selecting a series button in the header bar updates the entire application context:
* **E36, E38, E39, E46, E53, E60, E70, E90**:
  * Active Protocol: `🔌 K+DCAN OBD` (STD:OBD / DS2).
  * Modules dynamically populated for the chassis.
* **F10, F30, F15**:
  * Active Protocol: `⚡ ENET/DoIP UDS` (TCP/UDP port 6801 / Ethernet).
  * Direct support for `FEM_BODY`, `BDC_BODY`, `ZGW_01`/`ZGW2`, `CAS4`, `HU_NBT`, `ICM_QL`, `ACSM4`, etc.
* **All Series**:
  * Universal catalog of all 22 core BMW electronic module families.

---

## 3. Build & Deployment Commands

```powershell
cd C:\Users\Jawarens\Documents\GitHub\BimmerDesk64

# Check syntax
cargo check

# Run unit tests
cargo test -- --nocapture

# Build release executable
cargo build --release

# Deploy binary
Copy-Item "target\release\BimmerDesk.exe" "C:\EC-APPS\Utils\BimmerDesk64\BimmerDesk.exe" -Force
```

---

## 4. Coding & Branding Rules

* **Binary Name**: Must always be `BimmerDesk.exe` (no `-slint` suffix).
* **Branding**: Window title is `"BimmerDesk 64 v2.0 • Professional BMW Workshop Desk"`.
* **Status**: Bottom strip displays `"BimmerDesk 64 v2.0 • EDIABAS 64-Bit FFI Active"`.
