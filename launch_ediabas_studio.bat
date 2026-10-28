@echo off
title Apex EDIABAS ^& Script Studio v1.0.0 (64-Bit api64.dll)
cd /d "%~dp0"
set "PATH=C:\EDIABAS\BIN;%PATH%"
if exist "%~dp0apex-ediabas-studio.exe" (
    start "" "%~dp0apex-ediabas-studio.exe"
) else if exist "%~dp0target\release\apex-ediabas-studio.exe" (
    start "" "%~dp0target\release\apex-ediabas-studio.exe"
) else (
    echo Building Apex EDIABAS ^& Script Studio v1.0.0...
    cargo run --release
)
