# ProGit (pgh) — Reproducible Dummy Encrypted Backup & Restore Proof
# Runs entirely in an isolated temporary directory and deletes it afterward.
# Never touches real user projects or commits secrets.

$ErrorActionPreference = "Stop"
$tmp = Join-Path $env:TEMP ("progit-proof-" + [guid]::NewGuid().ToString("N"))
$proj = Join-Path $tmp "dummy-app"
New-Item -ItemType Directory -Path $proj -Force | Out-Null

$env:PROGIT_CONFIG_DIR = Join-Path $tmp "cfg"
$env:PROGIT_DATA_DIR   = Join-Path $tmp "data"
$env:PROGIT_CACHE_DIR  = Join-Path $tmp "cache"
$env:PROGIT_VAULT_PASSPHRASE = "proof-test-passphrase-only"
$env:PROGIT_NO_UPDATE_CHECK = "1"

try {
    Push-Location $proj
    git init -b main | Out-Null
    git config user.name "Proof Tester"
    git config user.email "proof@example.invalid"

    ".env`nsigning.key`n" | Set-Content -Path ".gitignore" -Encoding UTF8 -NoNewline
    "API_KEY=dummy_only_not_real_123456`nDB_URL=postgres://localhost/dummy_proof`n" | Set-Content -Path ".env" -Encoding UTF8 -NoNewline
    "-----BEGIN DUMMY SIGNING KEY-----`nNOT-A-REAL-PRIVATE-KEY-000000`n-----END DUMMY SIGNING KEY-----`n" | Set-Content -Path "signing.key" -Encoding UTF8 -NoNewline
    "console.log('dummy');`n" | Set-Content -Path "index.js" -Encoding UTF8 -NoNewline

    git add .gitignore index.js | Out-Null
    git commit -m "init dummy proof repo" | Out-Null

    $envHashBefore = (Get-FileHash -Algorithm SHA256 ".env").Hash.ToLower()
    $keyHashBefore = (Get-FileHash -Algorithm SHA256 "signing.key").Hash.ToLower()

    Write-Output "pgh version: $(pgh --version)"
    Write-Output "Before backup:"
    Write-Output "  .env        sha256=$envHashBefore"
    Write-Output "  signing.key sha256=$keyHashBefore"

    pgh init | Out-Null
    pgh project add . --name dummy-app
    pgh ignored scan dummy-app

    $vaultJson = pgh vault init dummy-app --json | ConvertFrom-Json
    $phrase = $vaultJson.recovery_phrase
    $wordCount = ($phrase -split '\s+').Count
    Write-Output "Vault initialized: id=$($vaultJson.vault_id) recovery_words=$wordCount (phrase NOT printed)"

    pgh backup dummy-app
    pgh vault verify dummy-app

    # Confirm ciphertext files exist inside .progit/ and plaintext strings do NOT appear in ciphertext
    $encFiles = Get-ChildItem -Path ".progit/objects" -File -Recurse
    $leaked = $false
    foreach ($f in $encFiles) {
        $text = [System.Text.Encoding]::UTF8.GetString([System.IO.File]::ReadAllBytes($f.FullName))
        if ($text -match "dummy_only_not_real|NOT-A-REAL-PRIVATE-KEY") { $leaked = $true }
    }
    Write-Output "Encrypted objects count: $($encFiles.Count) | Plaintext leak in .progit/objects: $leaked"
    if ($leaked) { throw "SECURITY FAILURE: plaintext leaked into vault objects!" }

    # Delete local ignored secret files
    Remove-Item ".env", "signing.key" -Force
    Write-Output "Deleted local .env and signing.key (exists: $(Test-Path '.env'), $(Test-Path 'signing.key'))"

    # Verify wrong recovery phrase is rejected
    $env:PROGIT_RECOVERY_PHRASE = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art"
    $wrongFailed = $false
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    $wrongOut = & pgh restore dummy-app --recovery 2>&1
    $wrongCode = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($wrongCode -ne 0) { $wrongFailed = $true }
    Write-Output "Wrong recovery phrase rejected: $wrongFailed (exit=$wrongCode)"
    if (-not $wrongFailed) { throw "SECURITY FAILURE: wrong recovery phrase was accepted!" }

    # Restore with valid 24-word BIP-39 recovery phrase
    $env:PROGIT_RECOVERY_PHRASE = $phrase
    pgh restore dummy-app --recovery

    $envHashAfter = (Get-FileHash -Algorithm SHA256 ".env").Hash.ToLower()
    $keyHashAfter = (Get-FileHash -Algorithm SHA256 "signing.key").Hash.ToLower()

    Write-Output "After restore:"
    Write-Output "  .env        sha256=$envHashAfter (match=$($envHashBefore -eq $envHashAfter))"
    Write-Output "  signing.key sha256=$keyHashAfter (match=$($keyHashBefore -eq $keyHashAfter))"

    if ($envHashBefore -ne $envHashAfter -or $keyHashBefore -ne $keyHashAfter) {
        throw "HASH MISMATCH after restore!"
    }
    Write-Output "PROOF RESULT: PASS"
} finally {
    Pop-Location -ErrorAction SilentlyContinue
    Remove-Item Env:PROGIT_RECOVERY_PHRASE -ErrorAction SilentlyContinue
    Remove-Item Env:PROGIT_VAULT_PASSPHRASE -ErrorAction SilentlyContinue
    Remove-Item Env:PROGIT_CONFIG_DIR -ErrorAction SilentlyContinue
    Remove-Item Env:PROGIT_DATA_DIR -ErrorAction SilentlyContinue
    Remove-Item Env:PROGIT_CACHE_DIR -ErrorAction SilentlyContinue
    Remove-Item Env:PROGIT_NO_UPDATE_CHECK -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    Write-Output "Temp dir removed."
}
