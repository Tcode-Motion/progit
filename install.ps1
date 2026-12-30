<#
.SYNOPSIS
    One-line installer for ProGit CLI (pgh) on Windows.
.USAGE
    irm https://raw.githubusercontent.com/Tcode-Motion/progit/main/install.ps1 | iex
#>
$ErrorActionPreference = "Stop"

$Repo = "Tcode-Motion/progit"
$Asset = "pgh-x86_64-pc-windows-msvc.exe"
$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\ProGit"
$Target = Join-Path $InstallDir "pgh.exe"

Write-Host "Installing ProGit (pgh) from github.com/$Repo ..." -ForegroundColor Cyan

$Release = Invoke-RestMethod "https://api.github.com/repos/$Repo/releases/latest"
$BinAsset = $Release.assets | Where-Object { $_.name -eq $Asset }
$SumAsset = $Release.assets | Where-Object { $_.name -eq "$Asset.sha256" }

if (-not $BinAsset) {
    Write-Host "No prebuilt release asset found yet. Building from source via Cargo..." -ForegroundColor Yellow
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Write-Error "Cargo not found. Install Rust (https://rustup.rs) or wait for the next release binary."
        exit 1
    }
    cargo install --git "https://github.com/$Repo.git" progit-cli --force
    Write-Host "Installed pgh via Cargo. Run: pgh guide" -ForegroundColor Green
    exit 0
}

New-Item -ItemType Directory -Force $InstallDir | Out-Null
$Tmp = Join-Path $env:TEMP $Asset
Invoke-WebRequest -Uri $BinAsset.browser_download_url -OutFile $Tmp -UseBasicParsing

if ($SumAsset) {
    $Expected = ((Invoke-RestMethod -Uri $SumAsset.browser_download_url).Trim() -split '\s+')[0].ToLower()
    $Actual = (Get-FileHash -Algorithm SHA256 $Tmp).Hash.ToLower()
    if ($Actual -ne $Expected) {
        Remove-Item -Force $Tmp
        Write-Error "SHA-256 verification FAILED! Expected $Expected, got $Actual."
        exit 1
    }
    Write-Host "[OK] SHA-256 verified ($Actual)" -ForegroundColor Green
}

Move-Item -Force $Tmp $Target

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$InstallDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$UserPath;$InstallDir", "User")
    Write-Host "[OK] Added $InstallDir to your User PATH (restart terminal to use bare 'pgh')." -ForegroundColor Green
}

Write-Host "Installed pgh to $Target. Run: pgh guide" -ForegroundColor Green
