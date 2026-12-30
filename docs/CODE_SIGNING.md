# Code Signing & Notarization Plan

> **Current Status (`v0.1.1`):** All prebuilt CLI binaries (`pgh`) and Desktop GUI installers (**Windows `.exe`/`.msi`**, **macOS `.dmg`**, **Linux `.AppImage`/`.deb`**) are **currently unsigned**. There is no paid EV/OV code-signing certificate or Apple Developer ID configured in this repository yet.

## Honest Warnings for Unsigned Builds

Users downloading `v0.1.1` binaries or installers will see standard OS security prompts:

- **Windows (SmartScreen):** Windows Defender SmartScreen may display *"Windows protected your PC"* because the binary is not Authenticode-signed. Click **More info → Run anyway** only after verifying the `.sha256` checksum from the official release page.
- **macOS (Gatekeeper):** macOS may block opening the unsigned `.dmg` / `.app` or `pgh` binary because it is not notarized by Apple. After verifying the `.sha256` checksum, remove the quarantine attribute locally:
  ```sh
  xattr -dr com.apple.quarantine /Applications/ProGit.app
  # or for CLI:
  xattr -d com.apple.quarantine ./pgh-aarch64-apple-darwin
  ```
- **Linux:** Verify the `.sha256` file with `sha256sum -c <file>.sha256`, then mark executable (`chmod +x <file>`).

Always verify SHA-256 digests published alongside every asset in GitHub Releases before running any unsigned binary.

---

## Planned Signing & Notarization Pipeline (Post-`v0.1.1`)

When certificates are acquired, add these secrets under **Repository Settings → Secrets and variables → Actions** and enable signing steps in `.github/workflows/release.yml`:

### 1. Windows (Authenticode)
- **Options:** SignPath Foundation (free OSS code signing for GPL projects) or Azure Trusted Signing / commercial OV/EV certificate.
- **Planned Secrets:**
  - `WINDOWS_CERTIFICATE` (base64 PFX)
  - `WINDOWS_CERTIFICATE_PASSWORD`
- **Integration:** Configure `bundle.windows.certificateThumbprint` / `timestampUrl` (`http://timestamp.digicert.com`) in `tauri.conf.json` or sign via `signtool.exe` in `release.yml`.

### 2. macOS (Apple Developer ID + Notarization + Stapling)
- **Requirement:** Paid Apple Developer Program membership (\$99/year).
- **Planned Secrets:**
  - `APPLE_CERTIFICATE` (base64 Developer ID Application `.p12`)
  - `APPLE_CERTIFICATE_PASSWORD`
  - `APPLE_SIGNING_IDENTITY` (`Developer ID Application: ...`)
  - `APPLE_ID`, `APPLE_PASSWORD` (app-specific password), `APPLE_TEAM_ID`
- **Integration:** Tauri 2 CLI automatically signs, submits to `notarytool`, and staples the notarization ticket when these environment variables are set on `macos-latest`.

### 3. Linux (Detached GPG Signatures)
- **Planned Secrets:** `GPG_PRIVATE_KEY`, `GPG_PASSPHRASE`
- **Integration:** Publish `.asc` detached signatures alongside `.sha256` checksums for `.AppImage`, `.deb`, and `pgh-x86_64-unknown-linux-gnu`.

### 4. Reproducible Release Checksums
- Every release artifact (CLI + GUI installers) **already** includes a `.sha256` checksum generated directly inside the GitHub Actions build runner that produced the artifact.
