$ErrorActionPreference = "Stop"
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path

# Auto-locate the Utkarsh Micro-OS project root containing desktop-ui\server.py
$ProjectRoot = $null
$rootCandidates = @(
    $ScriptDir,
    (Join-Path $env:USERPROFILE ".gemini\antigravity\scratch\utkarsh-micro-os-ca6"),
    (Join-Path $env:USERPROFILE ".gemini\antigravity\scratch\Utkarsh-Micro-OS-Portable"),
    (Join-Path $env:USERPROFILE "OneDrive\Desktop\utkarsh-micro-os-ca6"),
    (Join-Path $env:USERPROFILE "Desktop\utkarsh-micro-os-ca6")
)
foreach ($dir in $rootCandidates) {
    if ($dir -and (Test-Path (Join-Path $dir "desktop-ui\server.py"))) {
        $ProjectRoot = $dir
        break
    }
}
if (-not $ProjectRoot) {
    throw "Could not locate desktop-ui\server.py. Checked $ScriptDir and standard Utkarsh Micro-OS folders."
}

Set-Location $ProjectRoot

Write-Host "==================================================================" -ForegroundColor Cyan
Write-Host "  Utkarsh Micro-OS — Aurora Workstation Desktop (PowerShell)" -ForegroundColor Cyan
Write-Host "  Project Folder: $ProjectRoot" -ForegroundColor Gray
Write-Host "  URL: http://127.0.0.1:8765" -ForegroundColor Green
Write-Host "==================================================================" -ForegroundColor Cyan

function Resolve-WorkingPython {
    $candidates = @()
    if ($env:LOCALAPPDATA) {
        $candidates += Join-Path $env:LOCALAPPDATA "Python\bin\python.exe"
        $coreDirs = Get-ChildItem -Path (Join-Path $env:LOCALAPPDATA "Python") -Directory -Filter "pythoncore-*" -ErrorAction SilentlyContinue
        foreach ($d in $coreDirs) {
            $candidates += Join-Path $d.FullName "python.exe"
        }
    }
    $pathPythons = Get-Command python -All -ErrorAction SilentlyContinue | ForEach-Object { $_.Source }
    $candidates += ($pathPythons | Where-Object { $_ -and ($_ -notmatch '\\WindowsApps\\') })
    $candidates += ($pathPythons | Where-Object { $_ -and ($_ -match '\\WindowsApps\\') })

    foreach ($cand in ($candidates | Select-Object -Unique)) {
        if ($cand -and (Test-Path $cand)) {
            try {
                & $cand --version 2>$null | Out-Null
                if ($LASTEXITCODE -eq 0) {
                    return $cand
                }
            } catch {}
        }
    }
    throw "Could not find a working Python 3 executable. Please install Python 3 or check your PATH."
}

$pythonExe = Resolve-WorkingPython
Write-Host "  Python: $pythonExe" -ForegroundColor Gray

# Stop any stale server currently holding port 8765 so latest APIs always load
try {
    $conns = Get-NetTCPConnection -LocalPort 8765 -State Listen -ErrorAction SilentlyContinue
    foreach ($c in $conns) {
        if ($c.OwningProcess -gt 0) {
            Stop-Process -Id $c.OwningProcess -Force -ErrorAction SilentlyContinue
        }
    }
    if ($conns) { Start-Sleep -Milliseconds 400 }
} catch {}

$serverProc = Start-Process -FilePath $pythonExe -ArgumentList "`"$ProjectRoot\desktop-ui\server.py`"" -PassThru -NoNewWindow

# Wait up to 10 seconds for the server to listen on 127.0.0.1:8765
$ready = $false
for ($i = 0; $i -lt 40; $i++) {
    if ($serverProc.HasExited) {
        throw "Desktop Bridge Server exited early with code $($serverProc.ExitCode)."
    }
    try {
        $client = New-Object System.Net.Sockets.TcpClient("127.0.0.1", 8765)
        $client.Close()
        $ready = $true
        break
    } catch {
        Start-Sleep -Milliseconds 250
    }
}
if (-not $ready) {
    throw "Desktop Bridge Server did not start listening on http://127.0.0.1:8765 within 10 seconds."
}

# Open Windows File Explorer to the project folder
Start-Process -FilePath "explorer.exe" -ArgumentList "`"$ProjectRoot`""

# Open Aurora Workstation Desktop in a maximized Edge/Chrome App Window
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
