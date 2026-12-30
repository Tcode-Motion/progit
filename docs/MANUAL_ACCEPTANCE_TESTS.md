# Manual Acceptance Testing Checklist (Owner Handoff)

Use this checklist before approving any future `v1.0.0` tag or public release.

## 1. Branding & Logo Selection
- [ ] Open `branding/concepts/contact-sheet.html` in a browser.
- [ ] Compare all 12 concepts across Dark, Light, and Monochrome variants (plus `concept-01-branching-shield-ai.jpg`).
- [ ] Review `branding/LOGO_CONCEPTS.md` and select the final ProGit logo concept.

## 2. Desktop GUI (No-Install Preview)
- [ ] Run `.\dev-preview.ps1 -Mode vite` and verify all 15 screens render cleanly with honest browser-mode banner (no mock data).
- [ ] Optionally install `@tauri-apps/cli@^2` locally inside `apps/desktop/` and run `.\dev-preview.ps1 -Mode tauri`.
- [ ] Confirm Dashboard, Projects, Project Details, Git Sync, GitHub Integration, Backup, Vault, Verify, Restore, Passphrase Rotation, Settings, and Diagnostics invoke live `pgh` data.
- [ ] Confirm secrets entered in password inputs clear immediately and never appear in DevTools console, `localStorage`, or `sessionStorage`.

## 3. CLI (`pgh`) Acceptance
- [ ] Run `pgh --help` and `pgh --version`.
- [ ] Run `pgh doctor` and confirm all required checks are `OK` with zero tokens displayed.
- [ ] Run `pgh init` and `pgh config show` / `pgh config path`.
- [ ] Register a throwaway test repo with `pgh project add`, inspect with `pgh project info`, sync with `pgh sync --fetch-only`, and unregister with `pgh project remove`.
- [ ] On a throwaway repo with a fake `.env` file: run `pgh ignored scan`, `pgh vault init`, `pgh backup`, `pgh vault verify`, delete `.env`, and run `pgh restore --recovery`. Confirm byte-identical recovery.
- [ ] Run `pgh vault rotate-passphrase` and verify old passphrase fails while new passphrase and recovery phrase both work.

## 4. Security & Release Gates
- [ ] Confirm no real secrets, `.env`, `*.key`, `*.recovery`, or `*.db` files are staged in `git status`.
- [ ] Resolve GitHub Billing & plans settings when ready to re-enable hosted Actions CI runs.
- [ ] Optionally install `cargo-deny` and run `cargo deny check`.
- [ ] Schedule an external cryptographic review prior to public `v1.0.0`.
