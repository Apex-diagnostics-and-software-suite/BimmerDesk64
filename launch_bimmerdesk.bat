@echo off
title BimmerDesk 64-Bit (EDIABAS & BEST/2 Script Studio)
cd /d "%~dp0"
set "PATH=C:\EDIABAS\BIN;%PATH%"
if exist "%~dp0target\release\BimmerDesk.exe" (
    start "" "%~dp0target\release\BimmerDesk.exe"
) else if exist "C:\EC-APPS\Utils\BimmerDesk64\BimmerDesk.exe" (
    start "" "C:\EC-APPS\Utils\BimmerDesk64\BimmerDesk.exe"
) else (
    echo Building BimmerDesk release binary...
    cargo run --release
)

