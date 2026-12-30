# ProGit (`pgh`) Release Checklist

Before tagging a production release (`vX.Y.Z`):

1. **Code Quality & Tests**
   - [ ] `cargo fmt --all -- --check`
   - [ ] `cargo clippy --workspace --all-targets -- -D warnings`
   - [ ] `cargo test --workspace`
   - [ ] `npm run build` in `apps/desktop/`
2. **Security Review**
   - [ ] `cargo deny check` (using `deny.toml`)
   - [ ] `cargo audit` (no unresolved high/critical advisories)
   - [ ] Verify no secrets, `.env`, `*.key`, `*.recovery`, or `*.db` files are tracked in Git
   - [ ] External cryptographic review completed before claiming v1.0.0 production assurance
3. **Cross-Platform Verification**
   - [ ] CI green on `ubuntu-latest`, `macos-latest`, and `windows-latest`
   - [ ] Verify `pgh --version`, `pgh doctor`, `pgh init`, `pgh backup`, `pgh vault verify`, and `pgh restore --recovery` on clean environments
4. **Release Artifacts**
   - [ ] Update `docs/CHANGELOG.md` and workspace version in `Cargo.toml`
   - [ ] Tag `vX.Y.Z` and push tag to trigger `.github/workflows/release.yml`
   - [ ] Verify published SHA-256 checksums for every platform binary
