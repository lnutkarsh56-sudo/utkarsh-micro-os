@echo off
setlocal EnableDelayedExpansion
title Utkarsh Micro-OS - Modern Desktop Environment Launcher

rem 1. Auto-locate the Utkarsh Micro-OS project root containing desktop-ui\server.py
set "PROJECT_ROOT="
for %%D in (
    "%~dp0."
    "%USERPROFILE%\.gemini\antigravity\scratch\utkarsh-micro-os-ca6"
    "%USERPROFILE%\.gemini\antigravity\scratch\Utkarsh-Micro-OS-Portable"
    "%USERPROFILE%\OneDrive\Desktop\utkarsh-micro-os-ca6"
    "%USERPROFILE%\Desktop\utkarsh-micro-os-ca6"
) do (
    if not defined PROJECT_ROOT if exist "%%~fD\desktop-ui\server.py" (
        set "PROJECT_ROOT=%%~fD"
    )
)

if not defined PROJECT_ROOT (
    echo [ERROR] Could not find desktop-ui\server.py.
    echo Checked "%~dp0" and standard Utkarsh Micro-OS project folders.
    pause
    exit /b 1
)

set "SERVER_PY=%PROJECT_ROOT%\desktop-ui\server.py"
cd /d "%PROJECT_ROOT%"

rem 2. Resolve a working Python 3 executable
set "PYTHON_EXE="
if exist "%LOCALAPPDATA%\Python\bin\python.exe" (
    "%LOCALAPPDATA%\Python\bin\python.exe" --version >nul 2>&1
    if not errorlevel 1 set "PYTHON_EXE=%LOCALAPPDATA%\Python\bin\python.exe"
)

if not defined PYTHON_EXE (
    for /d %%D in ("%LOCALAPPDATA%\Python\pythoncore-*") do (
        if not defined PYTHON_EXE if exist "%%~fD\python.exe" (
            "%%~fD\python.exe" --version >nul 2>&1
            if not errorlevel 1 set "PYTHON_EXE=%%~fD\python.exe"
        )
    )
)

if not defined PYTHON_EXE (
    for /f "delims=" %%P in ('where python 2^>nul') do (
        if not defined PYTHON_EXE (
            echo %%P | findstr /i /c:"\WindowsApps\" >nul
            if errorlevel 1 (
                "%%~fP" --version >nul 2>&1
                if not errorlevel 1 set "PYTHON_EXE=%%~fP"
            )
        )
    )
)

if not defined PYTHON_EXE (
    for /f "delims=" %%P in ('where python 2^>nul') do (
        if not defined PYTHON_EXE (
            "%%~fP" --version >nul 2>&1
            if not errorlevel 1 set "PYTHON_EXE=%%~fP"
        )
    )
)

if not defined PYTHON_EXE (
    echo [ERROR] Could not find a working Python 3 executable.
    echo Checked "%LOCALAPPDATA%\Python\bin\python.exe" and PATH.
    pause
    exit /b 1
)

rem 3. Stop any stale listener holding port 8765
powershell -NoProfile -Command "$c = Get-NetTCPConnection -LocalPort 8765 -State Listen -ErrorAction SilentlyContinue; if ($c) { $c | ForEach-Object { if ($_.OwningProcess -gt 0) { Stop-Process -Id $_.OwningProcess -Force -ErrorAction SilentlyContinue } }; Start-Sleep -Milliseconds 350 }" >nul 2>&1

echo Starting Utkarsh Micro-OS Desktop Bridge Server on http://127.0.0.1:8765 ...
echo Project Root: %PROJECT_ROOT%
echo Using Python: %PYTHON_EXE%
start /min "Utkarsh Micro-OS Bridge Server" "%PYTHON_EXE%" "%SERVER_PY%"

rem 4. Wait up to 10 seconds for http://127.0.0.1:8765 to accept connections
powershell -NoProfile -Command "$ok=$false; for($i=0;$i -lt 40;$i++){ try{$c=New-Object Net.Sockets.TcpClient('127.0.0.1',8765);$c.Close();$ok=$true;break}catch{Start-Sleep -Milliseconds 250} }; if(-not $ok){exit 1}" >nul 2>&1
if errorlevel 1 (
    echo [ERROR] Desktop Bridge Server did not respond on http://127.0.0.1:8765 within 10 seconds.
    echo Running server directly to show error output:
    "%PYTHON_EXE%" "%SERVER_PY%"
    pause
    exit /b 1
)

echo [OK] Bridge server is live at http://127.0.0.1:8765
if /i "%~1"=="--no-browser" exit /b 0

if exist "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" (
    start "" "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" --app=http://127.0.0.1:8765 --start-maximized
) else if exist "C:\Program Files\Google\Chrome\Application\chrome.exe" (
    start "" "C:\Program Files\Google\Chrome\Application\chrome.exe" --app=http://127.0.0.1:8765 --start-maximized
) else (
    start "" http://127.0.0.1:8765
)
