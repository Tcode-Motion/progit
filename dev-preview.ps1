<#
.SYNOPSIS
    Launch the ProGit (pgh) Desktop GUI preview without installing any MSI/MSIX installer.
.DESCRIPTION
    Detects existing Rust, Cargo, Node.js, npm, and pgh binary. Does not reinstall working tools
    and never modifies system settings.
.PARAMETER Mode
    Preview mode: "vite" (browser/Vite dev server) or "tauri" (native Tauri 2 desktop window).
#>
param(
    [ValidateSet("vite", "tauri")]
    [string]$Mode = "vite"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$DesktopDir = Join-Path $RepoRoot "apps\desktop"

Write-Host "=== ProGit (pgh) No-Install Dev Preview ($Mode) ===" -ForegroundColor Cyan

foreach ($tool in @("node", "npm", "cargo", "rustc")) {
    $cmd = Get-Command $tool -ErrorAction SilentlyContinue
    if (-not $cmd) {
        Write-Error "Required tool '$tool' was not found on PATH. Please install it first."
        exit 1
    }
    Write-Host "[OK] $tool : $($cmd.Source)" -ForegroundColor Green
}

# Check local pgh binary (build only if missing) and add its folder to session PATH
$PghDebug = Join-Path $RepoRoot "target\debug"
$PghRelease = Join-Path $RepoRoot "target\release"
if (Test-Path (Join-Path $PghRelease "pgh.exe")) {
    $env:PATH = "$PghRelease;$env:PATH"
    Write-Host "[OK] Local pgh binary found ($PghRelease\pgh.exe)" -ForegroundColor Green
} elseif (Test-Path (Join-Path $PghDebug "pgh.exe")) {
    $env:PATH = "$PghDebug;$env:PATH"
    Write-Host "[OK] Local pgh binary found ($PghDebug\pgh.exe)" -ForegroundColor Green
} else {
    Write-Host "[INFO] Building local pgh debug binary..." -ForegroundColor Yellow
    Push-Location $RepoRoot
    cargo build -p progit-cli
    Pop-Location
    $env:PATH = "$PghDebug;$env:PATH"
}

# Install frontend dependencies from lockfile only if node_modules is missing
$NodeModules = Join-Path $DesktopDir "node_modules"
if (-not (Test-Path $NodeModules)) {
    Write-Host "[INFO] Installing frontend dependencies via npm ci..." -ForegroundColor Yellow
    Push-Location $DesktopDir
    npm ci
    Pop-Location
} else {
    Write-Host "[OK] Frontend node_modules present (skipping reinstall)" -ForegroundColor Green
}

Push-Location $DesktopDir
try {
    if ($Mode -eq "vite") {
        Write-Host "[INFO] Starting Vite frontend preview at http://localhost:1420 ..." -ForegroundColor Cyan
        npm run dev
    } else {
        $HasTauri = (Get-Command "cargo-tauri" -ErrorAction SilentlyContinue) -or (Test-Path (Join-Path $NodeModules ".bin\tauri.cmd"))
        if (-not $HasTauri) {
            Write-Host "[WARN] Tauri CLI is not installed yet." -ForegroundColor Yellow
            Write-Host "       To run the native Tauri desktop window, install locally in apps/desktop:" -ForegroundColor Yellow
            Write-Host "         cd apps/desktop && npm install -D @tauri-apps/cli@^2" -ForegroundColor Gray
            Write-Host "       Or launch the browser preview immediately with:" -ForegroundColor Yellow
            Write-Host "         .\dev-preview.ps1 -Mode vite" -ForegroundColor Gray
            exit 2
        }
        Write-Host "[INFO] Starting native Tauri 2 desktop development window..." -ForegroundColor Cyan
        if (Test-Path (Join-Path $NodeModules ".bin\tauri.cmd")) {
            npm run tauri dev
        } else {
            cargo tauri dev
        }
    }
} finally {
    Pop-Location
}
