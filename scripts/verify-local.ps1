<#
.SYNOPSIS
    Run the full ProGit CI verification suite locally (zero GitHub Actions minutes).
#>
$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot

Push-Location $RepoRoot
try {
    Write-Host "=== 1/6 cargo fmt --check ===" -ForegroundColor Cyan
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "=== 2/6 cargo check ===" -ForegroundColor Cyan
    cargo check --workspace --all-targets
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "=== 3/6 cargo clippy -D warnings ===" -ForegroundColor Cyan
    cargo clippy --workspace --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "=== 4/6 cargo test --workspace ===" -ForegroundColor Cyan
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "=== 5/6 cargo audit ===" -ForegroundColor Cyan
    if (Get-Command cargo-audit -ErrorAction SilentlyContinue) {
        cargo audit
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } else {
        Write-Host "[WARN] cargo-audit not installed; skipping." -ForegroundColor Yellow
    }

    Write-Host "=== 6/6 Desktop frontend tsc + vite build ===" -ForegroundColor Cyan
    Push-Location (Join-Path $RepoRoot "apps\desktop")
    try {
        npm run build
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        Pop-Location
    }

    Write-Host "`n[OK] All local CI checks PASSED!" -ForegroundColor Green
} finally {
    Pop-Location
}
