@echo off
setlocal
set "WIN_DIR=%~dp0"
if "%WIN_DIR:~-1%"=="\" set "WIN_DIR=%WIN_DIR:~0,-1%"
for /f "usebackq delims=" %%i in (`wsl -d Ubuntu-22.04 -- wslpath -a "%WIN_DIR%"`) do set "WSL_DIR=%%i"
echo Launching Utkarsh Micro-OS (x86_64 Limine Kernel) from "%WSL_DIR%" ...
wsl -d Ubuntu-22.04 -- bash -lc "sed -i 's/\r$//' \"%WSL_DIR%/scripts/launch_desktop_gui.sh\" && chmod +x \"%WSL_DIR%/scripts/launch_desktop_gui.sh\" && \"%WSL_DIR%/scripts/launch_desktop_gui.sh\""
