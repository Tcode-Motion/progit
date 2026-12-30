# Contributing to ProGit (`pgh`)

Thank you for contributing to ProGit!

## Development Prerequisites

- **Rust** (pinned in `rust-toolchain.toml`)
- **Git** CLI (with optional Git LFS)
- **GitHub CLI** (`gh`, optional)
- **Node.js 20+** and **npm** (for `apps/desktop/`)

## Workflow

1. Fork and clone `https://github.com/Tcode-Motion/progit`.
2. Create a focused feature branch.
3. Keep business logic inside shared crates under `crates/progit-*`.
4. **Never** add custom cryptography, `unsafe` code, or hardcoded secrets.
5. Verify everything locally before opening a pull request:

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo audit
```

For desktop GUI changes:

```sh
cd apps/desktop
npm ci
npm run build
```

## License

By contributing to ProGit, you agree that your contributions will be licensed under the **GNU General Public License v3.0 (`GPL-3.0-only`)**.
