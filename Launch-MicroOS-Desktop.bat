@echo off
title Utkarsh Micro-OS — Modern Desktop Environment Launcher
cd /d "%~dp0"

echo Starting Utkarsh Micro-OS Desktop Bridge Server on http://127.0.0.1:8765 ...
start /min "" python "%~dp0desktop-ui\server.py"
timeout /t 2 /nobreak >nul

if exist "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" (
    start "" "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" --app=http://127.0.0.1:8765 --start-maximized
) else if exist "C:\Program Files\Google\Chrome\Application\chrome.exe" (
    start "" "C:\Program Files\Google\Chrome\Application\chrome.exe" --app=http://127.0.0.1:8765 --start-maximized
) else (
    start "" http://127.0.0.1:8765
)
