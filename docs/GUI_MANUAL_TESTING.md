# ProGit Desktop GUI Manual Testing Checklist

- [ ] Launch via `.\dev-preview.ps1 -Mode tauri` — native window opens with Swiss Constellation logo.
- [ ] Toggle Dark ↔ Light theme; verify readable contrast across all 9 nav sections.
- [ ] Collapse and expand left sidebar; verify tooltips/icons remain clean.
- [ ] Click **Add Project → Browse Folder** on a throwaway folder; confirm it is NOT modified on selection.
- [ ] Test **Initialize Git** on a non-Git throwaway folder, then register it.
- [ ] Open repo in **Repositories → Changes**: modify a tracked file, inspect unified diff, stage/unstage, commit.
- [ ] Create and switch branches; confirm switching is blocked when working tree is dirty.
- [ ] Test **Sync** Fetch / Pull (`--ff-only`) / Push against a test repo.
- [ ] Open **Vault**: initialize vault, record 24-word recovery phrase, run **Backup**, run **Verify**, rotate passphrase, test **Restore** with recovery phrase.
- [ ] Open **Activity** and verify redacted non-sensitive operations are persisted across restarts.
- [ ] Confirm zero passphrases/recovery phrases appear in DevTools, `localStorage`, or `sessionStorage`.
