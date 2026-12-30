<#
.SYNOPSIS
    Build and upload a Windows release binary to GitHub Releases locally (zero Actions minutes).
.PARAMETER Tag
    Release tag, e.g. v0.1.1
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$Tag
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot

Push-Location $RepoRoot
try {
    & "$PSScriptRoot\verify-local.ps1"
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    cargo build --release --locked -p progit-cli
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $RelDir = Join-Path $RepoRoot "release-assets"
    New-Item -ItemType Directory -Force $RelDir | Out-Null
    $Out = Join-Path $RelDir "pgh-x86_64-pc-windows-msvc.exe"
    Copy-Item (Join-Path $RepoRoot "target\release\pgh.exe") $Out -Force
    $Hash = (Get-FileHash -Algorithm SHA256 $Out).Hash.ToLower()
    "$Hash  pgh-x86_64-pc-windows-msvc.exe" | Set-Content "$Out.sha256"

    gh release create $Tag $Out "$Out.sha256" --title "ProGit (pgh) $Tag" --generate-notes
    Write-Host "[OK] Published $Tag ($Hash)" -ForegroundColor Green
} finally {
    Pop-Location
}
