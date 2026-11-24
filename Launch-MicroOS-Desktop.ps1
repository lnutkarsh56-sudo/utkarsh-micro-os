$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $ProjectRoot

Write-Host "==================================================================" -ForegroundColor Cyan
Write-Host "  Utkarsh Micro-OS — Modern Desktop Environment (PowerShell)" -ForegroundColor Cyan
Write-Host "  Project Folder: $ProjectRoot" -ForegroundColor Gray
Write-Host "  URL: http://127.0.0.1:8765" -ForegroundColor Green
Write-Host "==================================================================" -ForegroundColor Cyan

# Start server in a background PowerShell job/process or launch browser after short delay
$serverProc = Start-Process -FilePath "python" -ArgumentList "`"$ProjectRoot\desktop-ui\server.py`"" -PassThru -NoNewWindow
Start-Sleep -Seconds 2

# Open Windows File Explorer to the project folder
Start-Process -FilePath "explorer.exe" -ArgumentList "`"$ProjectRoot`""

# Open Modern Desktop Environment in a maximized Edge/Chrome App Window
$edge = "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
$chrome = "C:\Program Files\Google\Chrome\Application\chrome.exe"
if (Test-Path $edge) {
    Start-Process -FilePath $edge -ArgumentList "--app=http://127.0.0.1:8765", "--start-maximized"
} elseif (Test-Path $chrome) {
    Start-Process -FilePath $chrome -ArgumentList "--app=http://127.0.0.1:8765", "--start-maximized"
} else {
    Start-Process "http://127.0.0.1:8765"
}

Write-Host ""
Write-Host "[OK] Utkarsh Micro-OS Desktop Environment is running!" -ForegroundColor Green
Write-Host "[OK] Windows File Explorer opened to: $ProjectRoot" -ForegroundColor Green
Write-Host "Keep this PowerShell window open while using the Desktop Environment (press Ctrl+C to stop)." -ForegroundColor Yellow

Wait-Process -Id $serverProc.Id
